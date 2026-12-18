//! Named comparison policies shared by the external verification runners.

use std::{collections::BTreeMap, fmt::Write as _};

use crate::{
    model::{CompiledFunction, CompiledTolerance, ToleranceSource},
    output::GeneratedFile,
};

#[derive(Default)]
pub(crate) struct Tolerances(BTreeMap<String, CompiledTolerance>);

#[derive(Debug, Clone, redb_derive::Value)]
pub(super) struct Policy {
    name: String,
    absolute: f64,
    relative: f64,
    quantity: String,
    unit: String,
    location: Option<String>,
}

impl Tolerances {
    pub(super) fn policies(&self) -> Vec<Policy> {
        self.0
            .iter()
            .map(|(name, t)| Policy {
                name: name.clone(),
                absolute: t.absolute,
                relative: t.relative,
                quantity: t.quantity.clone(),
                unit: t.unit.clone(),
                location: match &t.source {
                    ToleranceSource::Registry => None,
                    ToleranceSource::SourceOverride(location) => Some(location.clone()),
                },
            })
            .collect()
    }

    pub(super) fn merge(sources: &[super::Source]) -> anyhow::Result<Self> {
        let mut table = Self::default();
        for policy in sources.iter().flat_map(|s| &s.policies) {
            let tolerance = CompiledTolerance {
                absolute: policy.absolute,
                relative: policy.relative,
                quantity: policy.quantity.clone(),
                unit: policy.unit.clone(),
                source: policy
                    .location
                    .clone()
                    .map_or(ToleranceSource::Registry, ToleranceSource::SourceOverride),
            };
            if let Some(previous) = table.0.insert(policy.name.clone(), tolerance.clone()) {
                anyhow::ensure!(
                    previous == tolerance,
                    "conflicting tolerance {}",
                    policy.name
                );
            }
        }
        Ok(table)
    }

    pub(super) fn new(functions: &[CompiledFunction]) -> Self {
        let mut table = Self::default();
        let mut external = functions
            .iter()
            .filter(|f| {
                f.entry.spec.functions[f.function_index]
                    .verification_cases_file
                    .is_some()
            })
            .collect::<Vec<_>>();
        // A shared override takes the name of its first function in lexical order.
        external.sort_by_key(|f| &f.core.name);
        for function in external {
            let spec = &function.entry.spec.functions[function.function_index];
            for (field, tolerance) in spec
                .outputs
                .fields()
                .iter()
                .zip(&function.output_tolerances)
            {
                if table.0.values().any(|existing| existing == tolerance) {
                    continue;
                }
                let base = match tolerance.source {
                    ToleranceSource::Registry => {
                        format!("{}_{}", tolerance.quantity, tolerance.unit)
                    }
                    ToleranceSource::SourceOverride(_) => format!("{}_{}", spec.name, field.name),
                }
                .to_ascii_uppercase();
                let mut name = base.clone();
                let mut suffix = 2;
                while table.0.contains_key(&name) {
                    name = format!("{base}_{suffix}");
                    suffix += 1;
                }
                table.0.insert(name, tolerance.clone());
            }
        }
        table
    }

    pub(crate) fn name(&self, tolerance: &CompiledTolerance) -> &str {
        self.0
            .iter()
            .find(|(_, value)| *value == tolerance)
            .map(|(name, _)| name.as_str())
            .expect("external verification tolerance was collected")
    }

    pub(super) fn rust(&self) -> GeneratedFile {
        let mut text = super::rust::HEADER.to_owned();
        if !self.0.is_empty() {
            text.push_str("\nuse crate::cases::Tolerance;\n");
        }
        for (name, tolerance) in &self.0 {
            let CompiledTolerance {
                absolute,
                relative,
                quantity,
                unit,
                source,
            } = tolerance;
            let source = source_label(source);
            writeln!(text, "\npub(crate) const {name}: Tolerance = Tolerance {{ absolute: {absolute:?}, relative: {relative:?}, quantity: {quantity:?}, unit: {unit:?}, source: {source:?} }};").unwrap();
        }
        GeneratedFile::new("verification/tolerances.rs".into(), text)
    }

    pub(super) fn python(&self) -> GeneratedFile {
        let mut text = super::python::WRAPPER_HEADER.to_owned();
        if !self.0.is_empty() {
            text.push_str("\nfrom _helpers import Tolerance\n\n");
        }
        for (name, tolerance) in &self.0 {
            let CompiledTolerance {
                absolute,
                relative,
                quantity,
                unit,
                source,
            } = tolerance;
            let source = source_label(source)
                .chars()
                .collect::<Vec<_>>()
                .chunks(80)
                .map(|part| {
                    serde_json::to_string(&part.iter().collect::<String>())
                        .expect("string serializes")
                })
                .collect::<Vec<_>>()
                .join("\n");
            writeln!(text, "\n{name} = Tolerance(absolute={absolute:?}, relative={relative:?}, quantity={quantity:?}, unit={unit:?}, source={source})").unwrap();
        }
        GeneratedFile::new("tests/_tolerances.py".into(), text)
    }

    pub(super) fn native(&self) -> GeneratedFile {
        let mut text = super::native::HEADER.to_owned();
        text.push_str("\n#ifndef PTFKIT_TEST_TOLERANCES_H\n#define PTFKIT_TEST_TOLERANCES_H\n\n#include \"verification_cases.h\"\n");
        for (name, tolerance) in &self.0 {
            let CompiledTolerance {
                absolute,
                relative,
                quantity,
                unit,
                source,
            } = tolerance;
            let source = serde_json::to_string(&source_label(source)).expect("string serializes");
            writeln!(text, "\nstatic const ptfkit_test_tolerance {name} = {{{absolute:?}, {relative:?}, {quantity:?}, {unit:?}, {source}}};").unwrap();
        }
        text.push_str("\n#endif\n");
        GeneratedFile::new("tolerances.h".into(), text)
    }
}

fn source_label(source: &ToleranceSource) -> String {
    match source {
        ToleranceSource::Registry => "registry".to_owned(),
        ToleranceSource::SourceOverride(location) => format!("source override: {location}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::targets::{python, rust};
    use std::{fs, path::Path};

    #[test]
    fn external_model_reuses_policies_without_losing_source_locations() {
        let root = crate::test_support::fixture_root("external-model-tolerances");
        fs::write(
            root.join("specs/functions/example2026.yaml"),
            include_str!("../fixtures/neural.yaml"),
        )
        .unwrap();
        fs::write(
            root.join("specs/functions/controlled.npy"),
            include_bytes!("../fixtures/controlled.npy"),
        )
        .unwrap();
        let mut entries = crate::specs::load(&root).unwrap();
        fs::remove_dir_all(root).unwrap();
        let model = &mut entries[0].spec.functions[0];
        model.verification_cases_file = Some("example2026.yaml".into());
        for (field, location) in [
            ("mean", "Table 1"),
            ("std", "Table 2 \"a\" (p.\u{a0}5)"),
            ("shifted", "Table 1"),
        ] {
            model.verification_tolerances.insert(
                field.to_owned(),
                crate::model::VerificationToleranceOverride {
                    absolute: 0.001,
                    relative: None,
                    source_location: location.into(),
                },
            );
        }
        let functions = crate::compile::functions(entries.clone()).unwrap();
        let table = Tolerances::new(&functions);
        let registry = "VOLUMETRIC_WATER_CONTENT_VOLUME_FRACTION";
        let table1 = "CALC_PTF_EXAMPLE2026_MEAN";
        let table2 = "CALC_PTF_EXAMPLE2026_STD";
        for file in [table.rust(), table.native(), table.python()] {
            if file.path.extension().unwrap() != "rs" {
                assert!(file.contents.contains("Table 2 \\\"a\\\" (p.\u{a0}5)"));
            }
            for label in [
                "registry",
                "source override: Table 1",
                "source override: Table 2",
                registry,
                table1,
                table2,
            ] {
                assert_eq!(
                    file.contents.matches(label).count(),
                    1,
                    "{:?}: {label}",
                    file.path
                );
            }
        }

        let native = crate::neural::public::render(&entries, &Default::default(), &table)
            .unwrap()
            .unwrap();
        let rust = rust::verification::render(&functions, &table)
            .into_iter()
            .find(|file| file.path == Path::new("verification/generated/example2026.rs"))
            .unwrap()
            .contents;
        let py = &python::render_tests(&functions, &table)[0].contents;
        assert!(py.contains("assert_close(result, expected['value'], absolute="));
        assert!(py.contains("result_type=DenseStatistics"));
        assert!(py.contains("estimate=Estimate.from_string"));
        assert!(py.contains("CASES_CALC_PTF_EXAMPLE2026.assert_result(result, expected)"));
        assert!(py.contains("CASES_CALC_PTF_EXAMPLE2026.vector(use_out=use_out)"));
        assert!(py.contains("result = DenseModel().calc_ptf_example2026(**inputs, out=out)"));
        assert!(
            py.contains("CASES_CALC_PTF_EXAMPLE2026.assert_vector_result(result, expected, out)")
        );
        for (field, policy) in [
            ("mean", table1),
            ("std", table2),
            ("shifted", table1),
            ("secondary_mean", registry),
            ("secondary_std", registry),
        ] {
            for file in [&native.c_tests[0], &native.cpp_tests[0]] {
                assert!(file.contents.contains(&format!(
                    "check_expected(sample, \"{field}\", result.{field}, {policy})"
                )));
            }
            let call = format!("case.check_expected(\"{field}\", result.{field}, tol::{policy})")
                .parse::<proc_macro2::TokenStream>()
                .unwrap()
                .to_string();
            assert!(rust.contains(&call), "{call}");
            let entry = format!("'{field}': tol.{policy}");
            assert_eq!(py.matches(&entry).count(), 1, "{entry}");
        }
    }
}
