//! External QRF parameters and bindings for specification-defined calculations.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct QrfModel {
    pub(crate) artifact: String,
    pub(crate) trees: usize,
    pub(crate) name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) c_result: Option<String>,
    pub(crate) means: Vec<QrfMean>,
    pub(crate) quantiles: Vec<QrfQuantiles>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct QrfMean {
    pub(crate) name: String,
    pub(crate) variable: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct QrfQuantiles {
    pub(crate) name: String,
    pub(crate) variable: String,
    pub(crate) probabilities: BTreeMap<String, f64>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct QrfStatistics {
    pub(crate) component: usize,
    pub(crate) arguments: Vec<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct RawQrfStatistics {
    pub(crate) implementation_path: String,
    pub(crate) invocation: QrfStatistics,
}
