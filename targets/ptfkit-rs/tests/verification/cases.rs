use std::{
    collections::BTreeMap,
    fmt, fs,
    path::{Path, PathBuf},
    str::FromStr,
};

use serde::{
    Deserialize, Deserializer,
    de::{DeserializeSeed, IgnoredAny, MapAccess, Visitor},
};
use yaml_serde::Value;

use crate::tolerance::resolved_tolerance;

pub(crate) struct CasesDir {
    path: PathBuf,
}

impl CasesDir {
    pub(crate) fn new() -> Self {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let cases = manifest.join("../../specs/verification");
        let path = if cases.is_dir() {
            cases
        } else {
            manifest.join("tests/verification/data")
        };

        Self { path }
    }

    pub(crate) fn document(
        &self,
        file: &str,
        select: impl Fn(&str) -> bool,
    ) -> Result<Document, String> {
        let path = self.path.join(file);
        let bytes = fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        DocumentSeed(select)
            .deserialize(yaml_serde::Deserializer::from_slice(&bytes))
            .map_err(|error| format!("{}: {error}", path.display()))
    }
}

pub(crate) type Document = BTreeMap<String, Vec<Case>>;

#[derive(Deserialize)]
struct Verification {
    cases: Vec<Case>,
}

struct DocumentSeed<F>(F);

impl<'de, F: Fn(&str) -> bool> DeserializeSeed<'de> for DocumentSeed<F> {
    type Value = Document;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Document, D::Error> {
        deserializer.deserialize_map(self)
    }
}

impl<'de, F: Fn(&str) -> bool> Visitor<'de> for DocumentSeed<F> {
    type Value = Document;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a mapping of function names to verification cases")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Document, A::Error> {
        let mut document = Document::new();
        let Self(select) = self;
        while let Some(name) = map.next_key::<String>()? {
            if select(&name) {
                document.insert(name, map.next_value::<Verification>()?.cases);
            } else {
                map.next_value::<IgnoredAny>()?;
            }
        }
        Ok(document)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Tolerance {
    pub(crate) absolute: f64,
    pub(crate) relative: f64,
    pub(crate) quantity: &'static str,
    pub(crate) unit: &'static str,
    pub(crate) source: &'static str,
}

#[derive(Deserialize)]
pub(crate) struct Case {
    pub(crate) id: String,
    inputs: BTreeMap<String, Value>,
    expected: BTreeMap<String, f64>,
    estimate: Option<String>,
}

#[allow(dead_code)] // Generated callbacks use the accessors their case types need.
impl Case {
    pub(crate) fn estimate<T: FromStr<Err = String>>(&self) -> Result<T, String> {
        self.estimate.as_deref().unwrap_or("arithmetic").parse()
    }

    pub(crate) fn input(&self, name: &str) -> Result<f64, String> {
        self.inputs
            .get(name)
            .and_then(Value::as_f64)
            .ok_or_else(|| format!("inputs.{name}: expected a number"))
    }

    pub(crate) fn choice<T: FromStr<Err = String>>(&self, name: &str) -> Result<T, String> {
        self.inputs
            .get(name)
            .and_then(Value::as_str)
            .ok_or_else(|| format!("inputs.{name}: expected a string"))?
            .parse()
            .map_err(|error| format!("inputs.{name}: {error}"))
    }

    pub(crate) fn check_expected(
        &self,
        name: &str,
        actual: f64,
        policy: Tolerance,
    ) -> Result<(), String> {
        let &expected = self
            .expected
            .get(name)
            .ok_or_else(|| format!("expected.{name}: missing value"))?;
        let tolerance = resolved_tolerance(expected, policy.absolute, policy.relative);
        assertables::assert_in_delta_as_result!(actual, expected, tolerance)
            .map(|_| ())
            .map_err(|error| {
                format!(
                    "expected.{name}: {error}, quantity={}, unit={}, source={}",
                    policy.quantity, policy.unit, policy.source
                )
            })
    }
}
