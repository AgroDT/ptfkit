use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use crate::model::{Function, Verification};

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("cannot read verification file: {0}")]
    Read(#[from] std::io::Error),
    #[error("verification file resolves outside {root:?}")]
    OutsideDirectory { root: PathBuf },
    #[error("malformed verification file: {0}")]
    Yaml(#[from] serde_yaml::Error),
    #[error("missing verification cases for `{function}`")]
    Missing { function: String },
    #[error("invalid verification data at {location}: {message}")]
    Schema { location: String, message: String },
    #[error("invalid verification data: {0}")]
    Data(#[from] serde_json::Error),
}

pub(super) fn resolve(
    path: &Path,
    functions: &mut [Function],
    validator: &jsonschema::Validator,
) -> Result<(), Error> {
    let mut groups = read(path, validator)?;
    for function in functions {
        if let Some(group) = groups.remove(&function.name) {
            function.verification = group;
        } else if matches!(
            function.status.as_str(),
            "implemented" | "ready-for-implementation"
        ) {
            return Err(Error::Missing {
                function: function.name.clone(),
            });
        }
    }
    Ok(())
}

fn read(
    path: &Path,
    validator: &jsonschema::Validator,
) -> Result<BTreeMap<String, Verification>, Error> {
    let canonical = match fs::canonicalize(path) {
        Ok(canonical) => canonical,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(BTreeMap::new());
        }
        Err(error) => return Err(error.into()),
    };
    let root = fs::canonicalize(path.parent().expect("verification file has a parent"))?;
    if !canonical.starts_with(&root) {
        return Err(Error::OutsideDirectory { root });
    }
    let yaml: serde_yaml::Value = serde_yaml::from_slice(&fs::read(canonical)?)?;
    let value = serde_json::to_value(yaml)?;
    validator.validate(&value).map_err(|error| Error::Schema {
        location: error.instance_path().to_string(),
        message: error.to_string(),
    })?;
    Ok(serde_json::from_value(value)?)
}
