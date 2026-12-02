//! Prepare typed model arrays from the NumPy weights and YAML declarations.
use super::{
    Model, ModelError,
    engine::{Network, Scale},
};
use crate::model::{DenseEnsembleDefinition, Entry, NeuralChannel};
use anyhow::{Context, ensure};
use npyz::NpyFile;
use std::{collections::BTreeMap, fmt::Write as _, path::Path};

const HEADER: &str = "// @prepared by ptfkit-codegen; DO NOT COMMIT.\n";

pub(super) fn model_name(entry: &Entry) -> anyhow::Result<&str> {
    let network = entry
        .spec
        .functions
        .iter()
        .filter_map(|f| f.implementation.as_ref())
        .flat_map(|implementation| implementation.networks.values())
        .next()
        .context("missing network parameters")?;
    Path::new(&network.parameters.artifact.path)
        .file_stem()
        .and_then(|s| s.to_str())
        .context("model artifact needs a filename")
}

// Encode punctuation so distinct artifact stems remain distinct C identifiers.
pub(crate) fn model_symbol(name: &str) -> String {
    let mut symbol = String::new();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() {
            symbol.push(char::from(byte));
        } else {
            write!(symbol, "_{byte:02x}").unwrap();
        }
    }
    symbol
}

fn declarations(entry: &Entry) -> anyhow::Result<BTreeMap<usize, DenseEnsembleDefinition>> {
    let mut networks = BTreeMap::new();
    for implementation in entry
        .spec
        .functions
        .iter()
        .filter_map(|f| f.implementation.as_ref())
    {
        for definition in implementation.networks.values() {
            if let Some(previous) =
                networks.insert(definition.parameters.network, definition.clone())
                && previous != *definition
            {
                return Err(ModelError::ParameterDefinition {
                    network: definition.parameters.network,
                }
                .into());
            }
        }
    }
    ensure!(
        !networks.is_empty() && networks.keys().copied().eq(0..networks.len()),
        "network indices must be consecutive starting at zero"
    );
    Ok(networks)
}

fn c_float(value: f64) -> String {
    let bits = value.to_bits();
    let sign = if bits >> 63 != 0 { "-" } else { "" };
    let exponent = ((bits >> 52) & 0x7ff) as i32;
    let fraction = bits & 0x000f_ffff_ffff_ffff;
    if exponent == 0 {
        format!("{sign}0x0.{fraction:013x}p-1022")
    } else {
        format!("{sign}0x1.{fraction:013x}p{}", exponent - 1023)
    }
}

fn c_scales(scales: &[Scale]) -> String {
    let mut text = String::from("{");
    for scale in scales {
        let kind = match scale.kind.as_str() {
            "asis" => 0,
            "division" => 1,
            "logtr" => 2,
            "affine" => 3,
            "minmax" => 4,
            "linear" => 5,
            _ => unreachable!(),
        };
        let params = (0..3)
            .map(|i| c_float(scale.params.get(i).copied().unwrap_or(0.0)))
            .collect::<Vec<_>>()
            .join(",");
        write!(text, "{{{kind},{{{params}}}}},").unwrap();
    }
    text.push('}');
    text
}

pub(super) fn render(model: &Model, slug: &str) -> (String, String) {
    let mut c = format!(
        "{HEADER}/* Exact binary64 hexadecimal literals. */\n#include <ptfkit/detail/models.h>\nstatic const double weights[]={{\n"
    );
    let mut rust = format!(
        "{HEADER}use crate::dense_models::{{Model,engine::{{Network,Scale}}}};\nstatic WEIGHTS:[f64;{}]=[\n",
        model.data.len()
    );
    for values in model.data.chunks(8) {
        for value in values {
            write!(c, "{},", c_float(*value)).unwrap();
            write!(rust, "{value:?},").unwrap();
        }
        c.push('\n');
        rust.push('\n');
    }
    c.push_str("};\nstatic const ptfkit_detail_network networks[]={\n");
    rust.push_str("];\npub(super) fn builtin()->Model {let networks=vec![\n");
    for n in &model.networks {
        let widths = n
            .widths
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let activations = n
            .activations
            .iter()
            .map(|a| match a.as_str() {
                "linear" => "0",
                "sigmoid" => "1",
                "tansig" => "2",
                _ => "3",
            })
            .collect::<Vec<_>>()
            .join(",");
        writeln!(
            c,
            "{{{},{},{{{widths}}},{},{{{activations}}},{},{}}},",
            n.nboot,
            n.activations.len(),
            n.offset,
            c_scales(&n.inputs),
            c_scales(&n.outputs)
        )
        .unwrap();
        let rs_scales = |scales: &[Scale]| {
            scales
                .iter()
                .map(|s| {
                    format!(
                        "Scale{{kind:{:?}.into(),params:vec![{}]}}",
                        s.kind,
                        s.params
                            .iter()
                            .map(|v| format!("f64::from_bits(0x{:016x})", v.to_bits()))
                            .collect::<Vec<_>>()
                            .join(",")
                    )
                })
                .collect::<Vec<_>>()
                .join(",")
        };
        writeln!(rust,"Network{{nboot:{},widths:vec![{widths}],activations:vec![{}],inputs:vec![{}],outputs:vec![{}],offset:{}}},",n.nboot,n.activations.iter().map(|a|format!("{a:?}.into()")).collect::<Vec<_>>().join(","),rs_scales(&n.inputs),rs_scales(&n.outputs),n.offset).unwrap();
    }
    c.push_str("};\n");
    // C++-only SDK consumers compile this translation unit as C++.
    c.push_str("#ifdef __cplusplus\nextern \"C\"\n#endif\n");
    writeln!(c,"ptfkit_model_status ptfkit_detail_{slug}_builtin(ptfkit_model **out){{return ptfkit_detail_model_from_arrays(networks,weights,out);}}").unwrap();
    rust.push_str("];Model::from_bundled(networks,&WEIGHTS)}\n");
    (c, rust)
}

fn load(entry: &Entry) -> anyhow::Result<Model> {
    let declarations = declarations(entry)?;
    let artifact = declarations[&0].parameters.artifact.path.clone();
    let path = entry.path.parent().unwrap().join(&artifact);
    let scale = |c: &NeuralChannel| Scale {
        kind: c.scale.clone(),
        params: c.params.clone(),
    };
    let mut networks = Vec::with_capacity(declarations.len());
    let mut count = 0;
    for n in declarations.into_values() {
        ensure!(
            n.parameters.artifact.path == artifact,
            "networks in a source must share a parameter file"
        );
        let offset = count;
        count += n.members
            * n.widths
                .windows(2)
                .map(|w| (w[0] + 1) * w[1])
                .sum::<usize>();
        networks.push(Network {
            nboot: n.members,
            widths: n.widths,
            activations: n.activations,
            offset,
            inputs: n.inputs.iter().map(scale).collect(),
            outputs: n.outputs.iter().map(scale).collect(),
        });
    }
    let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
    let array = NpyFile::new(bytes.as_slice())?;
    ensure!(
        array.shape() == [count as u64],
        "{} must contain a one-dimensional array of {count} parameters",
        path.display()
    );
    let data = array.into_vec::<f64>()?;
    Ok(Model { networks, data })
}

pub(crate) fn prepare(root: &Path, entries: &[Entry]) -> anyhow::Result<()> {
    let mut prepared = std::collections::BTreeSet::new();
    for entry in entries
        .iter()
        .filter(|e| e.spec.functions.iter().any(super::public::enabled))
    {
        let model = load(entry)?;
        let name = model_name(entry)?;
        let (c, rust) = render(&model, &model_symbol(name));
        let c_path = root.join(format!("targets/ptfkit-native/model_data/{name}.c"));
        let rs_path = root.join(format!("targets/ptfkit-rs/src/model_data/{name}.rs"));
        if prepared.contains(&rs_path) {
            ensure!(
                std::fs::read_to_string(&rs_path)? == rust,
                "conflicting model data for {name}"
            );
            continue;
        }
        std::fs::create_dir_all(c_path.parent().unwrap())?;
        std::fs::create_dir_all(rs_path.parent().unwrap())?;
        std::fs::write(&c_path, c)?;
        std::fs::write(&rs_path, rust)?;
        prepared.insert(c_path);
        prepared.insert(rs_path);
    }
    for directory in [
        // Remove arrays left by earlier checkouts before packaging src/**.
        root.join("targets/ptfkit-rs/src/prepared"),
        root.join("targets/ptfkit-native/prepared"),
        root.join("targets/ptfkit-native/model_data"),
        root.join("targets/ptfkit-rs/src/model_data"),
    ] {
        if !directory.exists() {
            continue;
        }
        for file in std::fs::read_dir(directory)? {
            let path = file?.path();
            if path.is_file()
                && !prepared.contains(&path)
                && path
                    .extension()
                    .is_some_and(|ext| ext == "c" || ext == "rs")
                && !path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("qrf_")
                && std::fs::read_to_string(&path)?.starts_with(HEADER)
            {
                std::fs::remove_file(path)?;
            }
        }
    }
    Ok(())
}
