//! Bundled quantile regression forests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModelError;
impl std::fmt::Display for ModelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("invalid QRF model or input")
    }
}
impl std::error::Error for ModelError {}

/// Immutable parameters of a bundled EU-PTF v2 model.
#[derive(Debug)]
pub struct Euptf2Model {
    id: usize,
    name: &'static str,
    trees: usize,
    data: &'static [u8],
    probabilities: &'static [f64],
}
pub(crate) struct Euptf2Prediction {
    pub(crate) mean: Vec<f64>,
    pub(crate) quantiles: Vec<Vec<f64>>,
}
impl Euptf2Model {
    /// Select a bundled model by its scientific name.
    pub fn builtin(name: &str) -> Result<&'static Self, ModelError> {
        MODELS.iter().find(|m| m.name == name).ok_or(ModelError)
    }
    fn statistics(
        &self,
        component: usize,
        inputs: &[f64],
        probabilities: &[f64],
    ) -> Result<(f64, Vec<f64>), ModelError> {
        if inputs.iter().any(|x| x.is_nan()) {
            return Err(ModelError);
        }
        let mut mean = 0.0;
        let mut samples = Vec::with_capacity(self.trees);
        for tree in 0..self.trees {
            let mut index = component * self.trees + tree;
            loop {
                let node = &self.data[index * 28..][..28];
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
                index = if inputs[integer(8)] <= number(12) {
                    left
                } else {
                    integer(4)
                };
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
        Ok((
            mean / self.trees as f64,
            probabilities.iter().map(|p| quantile(*p)).collect(),
        ))
    }
}

include!("detail/qrf.rs");
