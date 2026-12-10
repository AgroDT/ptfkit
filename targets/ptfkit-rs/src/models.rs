//! Locally installed quantile regression forests.

use std::{
    collections::BTreeMap,
    fs,
    io::{self, Cursor},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

const NODE_SIZE: usize = 28;
const NODE_DTYPE: &str =
    "[('left','<u4'),('right','<u4'),('feature','<u4'),('value','<f8'),('sample','<f8')]";

/// Entry point for evaluating EU-PTF v2 pedotransfer functions.
pub use crate::szabo_weynants_weber2021::QrfCollection as Euptf2;
pub use crate::szabo_weynants_weber2021::{
    Awc, Awc2, Fc, Fc2, Ks, Mvg, QrfBatchInputs as Euptf2BatchInputs, QrfInputs as Euptf2Inputs,
    Ths, Vg, Wp,
};

#[cfg(feature = "hf")]
pub(crate) fn download_weights(
    repository: &str,
    revision: &str,
    files: impl Iterator<Item = &'static str> + Clone,
) -> io::Result<PathBuf> {
    let (owner, name) = repository
        .split_once('/')
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "expected a Hub repository"))?;
    let client = hf_hub::HFClientSync::new().map_err(io::Error::other)?;
    let repository = client.model(owner, name);
    let paths = files.clone().map(str::to_owned).collect();
    let offline = std::env::var("HF_HUB_OFFLINE").is_ok_and(|value| {
        matches!(
            value.to_ascii_uppercase().as_str(),
            "1" | "ON" | "YES" | "TRUE"
        )
    });
    let directory = repository
        .snapshot_download()
        .revision(revision)
        .allow_patterns(paths)
        .local_files_only(offline)
        .send()
        .map_err(io::Error::other)?;
    for file in files {
        let path = directory.join(file);
        fs::metadata(&path).map_err(|error| {
            io::Error::new(error.kind(), format!("{}: {error}", path.display()))
        })?;
    }
    Ok(directory)
}

impl Euptf2 {
    /// Fetch the pinned set of forests into the standard Hugging Face Hub cache.
    #[cfg(feature = "hf")]
    pub fn download() -> io::Result<Self> {
        let (repository, revision) = QRF_SZABO_WEYNANTS_WEBER2021_HF;
        let files = QRF_SZABO_WEYNANTS_WEBER2021
            .iter()
            .map(|model| model.file)
            .chain(["LICENSE"]);
        download_weights(repository, revision, files).map(Self::from_dir)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct QrfDirectory {
    directory: PathBuf,
    forests: Arc<Mutex<BTreeMap<usize, Arc<QrfForest>>>>,
}

impl QrfDirectory {
    pub(crate) fn new(directory: impl AsRef<Path>) -> Self {
        Self {
            directory: directory.as_ref().to_owned(),
            forests: Arc::default(),
        }
    }

    fn forest(&self, forest: &'static Forest) -> io::Result<Arc<QrfForest>> {
        let mut forests = self
            .forests
            .lock()
            .map_err(|_| io::Error::other("QRF forest cache lock is poisoned"))?;
        if let Some(model) = forests.get(&forest.id) {
            return Ok(Arc::clone(model));
        }

        let model = Arc::new(QrfForest::open_in(&self.directory, forest)?);
        forests.insert(forest.id, Arc::clone(&model));
        Ok(model)
    }

    pub(crate) fn prepare<P, T>(
        &self,
        ptf: P,
        variant: &QrfVariant,
        forests: &'static [Forest],
        names: &[&str],
        inputs: &[Option<f64>],
        result: fn(QrfPrediction) -> T,
    ) -> io::Result<PreparedQrf<P, T>> {
        let forest = &forests[variant.forest];
        let inputs = variant
            .predictors
            .iter()
            .map(|&index| {
                let name = names[index];
                let value = predictor(forest.name, name, inputs[index])?;
                if value.is_nan() {
                    return Err(invalid_predictor(forest.name, name, "is NaN"));
                }
                Ok(value)
            })
            .collect::<io::Result<Vec<_>>>()?;
        let forest = self.forest(forest)?;
        Ok(PreparedQrf {
            ptf,
            forest,
            inputs,
            result,
        })
    }

    pub(crate) fn prepare_batch<'a, P, T>(
        &self,
        ptf: P,
        variant: &QrfVariant,
        forests: &'static [Forest],
        names: &[&str],
        inputs: &[Option<&'a [f64]>],
        result: fn(QrfPrediction) -> T,
    ) -> io::Result<PreparedQrfBatch<'a, P, T>> {
        let forest = &forests[variant.forest];
        let mut columns = Vec::with_capacity(variant.predictors.len());
        let mut count = None;
        for &index in variant.predictors {
            let name = names[index];
            let column = predictor(forest.name, name, inputs[index])?;
            let expected = *count.get_or_insert(column.len());
            if column.len() != expected {
                return Err(invalid_predictor(
                    forest.name,
                    name,
                    &format!("has {} rows, expected {expected}", column.len()),
                ));
            }
            if let Some(row) = column.iter().position(|value| value.is_nan()) {
                return Err(invalid_predictor(
                    forest.name,
                    name,
                    &format!("is NaN at row {row}"),
                ));
            }
            columns.push(column);
        }

        let forest = self.forest(forest)?;
        Ok(PreparedQrfBatch {
            ptf,
            forest,
            columns,
            count: count.unwrap_or(0),
            result,
        })
    }
}

fn predictor<T>(model: &str, name: &str, input: Option<T>) -> io::Result<T> {
    input.ok_or_else(|| invalid_predictor(model, name, "is missing"))
}

fn invalid_predictor(model: &str, name: &str, reason: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("{model}: predictor {name} {reason}"),
    )
}

#[derive(Debug)]
pub(crate) struct QrfVariant {
    pub(crate) forest: usize,
    pub(crate) predictors: &'static [usize],
}

pub(crate) fn select_variant<'a, P: Copy, T>(
    choice: usize,
    inputs: &[Option<T>],
    variants: &'a [(P, QrfVariant)],
    rows: &[(u64, usize)],
    target: &str,
) -> io::Result<(P, &'a QrfVariant)> {
    let index = if choice == 0 {
        let available = inputs
            .iter()
            .enumerate()
            .fold(0_u64, |mask, (index, value)| {
                mask | (u64::from(value.is_some()) << index)
            });
        rows.iter()
            .find_map(|&(mask, model)| (mask == available).then_some(model))
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("no published {target} recommendation for the available predictors"),
                )
            })?
    } else {
        choice - 1
    };
    let (ptf, variant) = &variants[index];
    Ok((*ptf, variant))
}

/// A selected model bound to one validated observation.
#[derive(Debug)]
pub struct PreparedQrf<P, T> {
    ptf: P,
    forest: Arc<QrfForest>,
    inputs: Vec<f64>,
    result: fn(QrfPrediction) -> T,
}

impl<P: Copy, T> PreparedQrf<P, T> {
    /// The concrete PTF selected during preparation.
    pub fn ptf(&self) -> P {
        self.ptf
    }

    /// Evaluate the bound observation.
    pub fn calc(&self) -> Result<T, ModelError> {
        let mut samples = Vec::with_capacity(self.forest.forest.trees);
        self.forest
            .evaluate(&self.inputs, &mut samples)
            .map(self.result)
    }
}

/// A selected model bound to validated, borrowed predictor columns.
#[derive(Debug)]
pub struct PreparedQrfBatch<'a, P, T> {
    ptf: P,
    forest: Arc<QrfForest>,
    columns: Vec<&'a [f64]>,
    count: usize,
    result: fn(QrfPrediction) -> T,
}

impl<P: Copy, T> PreparedQrfBatch<'_, P, T> {
    /// The concrete PTF selected for the entire batch.
    pub fn ptf(&self) -> P {
        self.ptf
    }

    /// Evaluate the bound observations in row order.
    pub fn calc(&self) -> Result<Vec<T>, ModelError> {
        let mut samples = Vec::with_capacity(self.forest.forest.trees);
        let mut inputs = vec![0.0; self.columns.len()];
        let calculate = self.forest.forest.calculate;
        (0..self.count)
            .map(|row| {
                for (value, column) in inputs.iter_mut().zip(&self.columns) {
                    *value = column[row];
                }
                calculate(
                    &self.forest,
                    &inputs,
                    self.forest.forest.probabilities,
                    &mut samples,
                )
                .map(self.result)
            })
            .collect()
    }
}

type Calculate = fn(&QrfForest, &[f64], &[f64], &mut Vec<f64>) -> Result<QrfPrediction, ModelError>;

#[derive(Debug)]
pub(crate) struct Forest {
    id: usize,
    name: &'static str,
    pub(crate) file: &'static str,
    trees: usize,
    components: usize,
    probabilities: &'static [f64],
    calculate: Calculate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModelError;

impl std::fmt::Display for ModelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("invalid QRF model or input")
    }
}
impl std::error::Error for ModelError {}

pub(crate) struct QrfForest {
    forest: &'static Forest,
    data: Vec<u8>,
    data_offset: usize,
}

impl std::fmt::Debug for QrfForest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("QrfForest")
            .field("name", &self.forest.name)
            .finish_non_exhaustive()
    }
}

pub(crate) struct QrfPrediction {
    values: [f64; QRF_MAX_OUTPUTS],
    len: usize,
}

impl QrfPrediction {
    fn new(len: usize) -> Self {
        Self {
            values: [f64::NAN; QRF_MAX_OUTPUTS],
            len,
        }
    }

    pub(crate) fn values(self) -> impl Iterator<Item = f64> {
        self.values.into_iter().take(self.len)
    }
}

impl QrfForest {
    #[allow(
        dead_code,
        reason = "used by generated bindings without a recommendation table"
    )]
    pub(crate) fn from_dir(
        directory: impl AsRef<Path>,
        name: &str,
        models: &'static [Forest],
    ) -> io::Result<Self> {
        let forest = models
            .iter()
            .find(|forest| forest.name == name)
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, format!("unknown QRF model {name}"))
            })?;
        Self::open_in(directory.as_ref(), forest)
    }

    fn open_in(directory: &Path, forest: &'static Forest) -> io::Result<Self> {
        let path = directory.join(forest.file);
        Self::open(&path, forest)
            .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", path.display())))
    }

    fn open(path: &Path, forest: &'static Forest) -> io::Result<Self> {
        let data = fs::read(path)?;
        let array = npyz::NpyFile::new(Cursor::new(&data[..]))?;
        let header = array.header();
        if header.shape().len() != 1
            || header.len() < (forest.trees * forest.components) as u64
            || header.dtype() != npyz::DType::parse(NODE_DTYPE)?
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid QRF NPY array",
            ));
        }
        let nodes = header.len();
        let data_offset = array.into_inner().position() as usize;
        if nodes.checked_mul(NODE_SIZE as u64) != Some((data.len() - data_offset) as u64) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid QRF NPY data length",
            ));
        }
        Ok(Self {
            forest,
            data,
            data_offset,
        })
    }

    #[allow(
        dead_code,
        reason = "used by generated bindings without a recommendation table"
    )]
    pub(crate) fn calculate(&self, id: usize, inputs: &[f64]) -> Result<QrfPrediction, ModelError> {
        if id != self.forest.id || inputs.iter().any(|value| value.is_nan()) {
            return Err(ModelError);
        }
        self.evaluate(inputs, &mut Vec::with_capacity(self.forest.trees))
    }

    fn evaluate(
        &self,
        inputs: &[f64],
        samples: &mut Vec<f64>,
    ) -> Result<QrfPrediction, ModelError> {
        (self.forest.calculate)(self, inputs, self.forest.probabilities, samples)
    }

    fn statistics(
        &self,
        component: usize,
        inputs: &[f64],
        probabilities: &[f64],
        quantiles: &mut [f64],
        samples: &mut Vec<f64>,
    ) -> Result<f64, ModelError> {
        let data = &self.data[self.data_offset..];
        let mut mean = 0.0;
        samples.clear();
        for tree in 0..self.forest.trees {
            let mut index = component * self.forest.trees + tree;
            loop {
                let offset = index.checked_mul(NODE_SIZE).ok_or(ModelError)?;
                let node = data
                    .get(offset..)
                    .and_then(|bytes| bytes.get(..NODE_SIZE))
                    .ok_or(ModelError)?;
                let integer = |offset| {
                    u32::from_le_bytes(node[offset..offset + 4].try_into().unwrap()) as usize
                };
                let number =
                    |offset| f64::from_le_bytes(node[offset..offset + 8].try_into().unwrap());
                let left = integer(0);
                if left == 0 {
                    mean += number(12);
                    samples.push(number(20));
                    break;
                }
                let next = if *inputs.get(integer(8)).ok_or(ModelError)? <= number(12) {
                    left
                } else {
                    integer(4)
                };
                if next <= index {
                    return Err(ModelError);
                }
                index = next;
            }
        }
        samples.sort_by(f64::total_cmp);
        let quantile = |p: f64| {
            let h = (samples.len() - 1) as f64 * p;
            let lo = h.floor() as usize;
            let hi = h.ceil() as usize;
            let g = h - lo as f64;
            if lo == hi || samples[lo] == samples[hi] {
                samples[lo]
            } else {
                (1.0 - g) * samples[lo] + g * samples[hi]
            }
        };
        for (value, probability) in quantiles.iter_mut().zip(probabilities) {
            *value = quantile(*probability);
        }
        Ok(mean / self.forest.trees as f64)
    }
}

include!("detail/qrf.rs");
