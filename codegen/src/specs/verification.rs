use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::Deserialize;
use serde_json::{Map, Value};

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("verification file {path:?} cannot be read: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("verification file {path:?} resolves outside {root:?}")]
    OutsideDirectory { path: PathBuf, root: PathBuf },
    #[error("verification file {path:?} is malformed: {source}")]
    Yaml {
        path: PathBuf,
        #[source]
        source: serde_yaml::Error,
    },
    #[error("invalid verification for `{function}` in {path:?}: {source}")]
    InvalidGroup {
        path: PathBuf,
        function: String,
        #[source]
        source: serde_yaml::Error,
    },
    #[error("move verification_tolerances for `{function}` to its tolerances in {path:?}")]
    InlineTolerances { path: PathBuf, function: String },
    #[error("move inline QRF verification cases for `{function}` to {path:?}")]
    InlineQrf { function: String, path: PathBuf },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Group {
    cases: Vec<Value>,
    #[serde(default)]
    tolerances: Map<String, Value>,
}

pub(super) fn resolve(
    path: &Path,
    spec: &mut Value,
    mut dependency: impl FnMut(&Path),
) -> Result<Vec<usize>, Error> {
    let mut document = None;
    let mut external = Vec::new();
    for (index, function) in spec
        .get_mut("functions")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
        .enumerate()
    {
        let Some(name) = function.get("name").and_then(Value::as_str) else {
            continue;
        };
        if function.get("verification_cases").is_some() {
            if function.pointer("/implementation/qrf_model").is_some() {
                return Err(Error::InlineQrf {
                    function: name.to_owned(),
                    path: path.to_owned(),
                });
            }
            continue;
        }
        let groups = match &mut document {
            Some(groups) => groups,
            None => {
                dependency(path);
                document.insert(read(path)?)
            }
        };
        let Some(group) = groups.remove(name) else {
            // The schema enforces a nonempty list for code-generating statuses.
            function["verification_cases"] = Value::Array(Vec::new());
            continue;
        };
        if function.get("verification_tolerances").is_some() {
            return Err(Error::InlineTolerances {
                path: path.to_owned(),
                function: name.to_owned(),
            });
        }
        let group: Group = serde_yaml::from_value(group).map_err(|source| Error::InvalidGroup {
            path: path.to_owned(),
            function: name.to_owned(),
            source,
        })?;
        function["verification_cases"] = Value::Array(group.cases);
        function["verification_tolerances"] = Value::Object(group.tolerances);
        external.push(index);
    }
    Ok(external)
}

fn read(path: &Path) -> Result<serde_yaml::Mapping, Error> {
    let read_error = |source| Error::Read {
        path: path.to_owned(),
        source,
    };
    let canonical = match fs::canonicalize(path) {
        Ok(canonical) => canonical,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(serde_yaml::Mapping::new());
        }
        Err(error) => return Err(read_error(error)),
    };
    let root = fs::canonicalize(path.parent().expect("verification file has a parent"))
        .map_err(read_error)?;
    if !canonical.starts_with(&root) {
        return Err(Error::OutsideDirectory {
            path: path.to_owned(),
            root,
        });
    }
    let bytes = fs::read(canonical).map_err(read_error)?;
    serde_yaml::from_slice(&bytes).map_err(|source| Error::Yaml {
        path: path.to_owned(),
        source,
    })
}
