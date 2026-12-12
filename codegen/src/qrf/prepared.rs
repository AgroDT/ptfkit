//! Typed Rust bindings for QRF collections with published recommendations.

use std::fmt::Write as _;

use super::{collection::Collection, selection::Plan};

pub(super) fn render(collection: &Collection<'_>, plan: &Plan<'_>) -> anyhow::Result<String> {
    let key = collection.entry.slug.to_ascii_uppercase();
    let mut rust = format!(
        "//! Prepared quantile regression forest predictions and statistics.\n\n\
         use crate::models::{{QRF_{key}, PreparedQrf, PreparedQrfBatch, QrfDirectory, QrfPrediction, QrfVariant, select_variant}};\n\
         use std::{{io, path::Path}};\n\n\
         /// Entry point for evaluating this collection's pedotransfer functions.\n\
         #[derive(Clone, Debug)]\n\
         pub struct QrfCollection(QrfDirectory);\n\n\
         impl QrfCollection {{\n\
             /// Use locally available weights.\n\
             pub fn from_dir(directory: impl AsRef<Path>) -> Self {{\n\
                 Self(QrfDirectory::new(directory))\n\
             }}\n\
         }}\n"
    );

    for (name, lifetime, element, constness, summary) in [
        (
            "QrfInputs",
            "",
            "f64",
            "const ",
            "Predictor values for one observation.",
        ),
        (
            "QrfBatchInputs",
            "<'a>",
            "&'a [f64]",
            "",
            "Borrowed predictor columns for a batch.",
        ),
    ] {
        writeln!(
            rust,
            "\n/// {summary}\n#[derive(Clone, Debug)]\npub struct {name}{lifetime} {{"
        )?;
        for (index, predictor) in plan.predictors.iter().enumerate() {
            if index < plan.required_count {
                writeln!(rust, "{predictor}: {element},")?;
            } else {
                writeln!(rust, "{predictor}: Option<{element}>,")?;
            }
        }
        let required = &plan.predictors[..plan.required_count];
        let arguments = required
            .iter()
            .map(|name| format!("{name}: {element}"))
            .collect::<Vec<_>>()
            .join(", ");
        writeln!(
            rust,
            "}}\n\nimpl{lifetime} {name}{lifetime} {{\n\
             /// Create inputs from the required predictors.\n\
             pub {constness}fn new({arguments}) -> Self {{ Self {{ {},",
            required.join(",")
        )?;
        for predictor in &plan.predictors[plan.required_count..] {
            writeln!(rust, "{predictor}: None,")?;
        }
        rust.push_str("}}\n");
        for predictor in &plan.predictors[plan.required_count..] {
            let description = collection.models.iter().find_map(|model| {
                collection.entry.spec.functions[model.function_index]
                    .inputs
                    .iter()
                    .find_map(|input| {
                        if let crate::model::Input::Parameter(parameter) = input
                            && parameter.name == *predictor
                        {
                            Some(format!("{} ({})", parameter.description, parameter.unit))
                        } else {
                            None
                        }
                    })
            });
            writeln!(
                rust,
                "\n/// Set `{predictor}`. {}\n#[must_use]\npub {constness}fn with_{predictor}(mut self, value: {element}) -> Self {{ self.{predictor}=Some(value); self }}",
                description
                    .as_deref()
                    .unwrap_or_default()
                    .replace('\n', " ")
            )?;
        }

        let count = plan.predictors.len();
        writeln!(
            rust,
            "\nfn values(&self) -> [Option<{element}>;{count}] {{ ["
        )?;
        for (index, predictor) in plan.predictors.iter().enumerate() {
            if index < plan.required_count {
                writeln!(rust, "Some(self.{predictor}),")?;
            } else {
                writeln!(rust, "self.{predictor},")?;
            }
        }
        rust.push_str("] }\n}\n");
    }

    writeln!(
        rust,
        "\nconst PREDICTORS: &[&str] = &{:?};",
        plan.predictors
    )?;

    for target in &plan.targets {
        let name = target.name;
        let method = &target.method;
        let ty = &target.type_name;
        let result = target.result_type;
        let first = target.variants[0].model;
        let fields = collection.entry.spec.functions[first.function_index]
            .outputs
            .fields();
        let static_name = method.to_ascii_uppercase();
        writeln!(
            rust,
            "\n/// Model selection for `{name}`.\n\
             #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]\n\
             pub enum {ty} {{\n\
             /// Use the published recommendation for the available predictors.\n\
             #[default]\nAuto,"
        )?;
        for variant in &target.variants {
            writeln!(
                rust,
                "/// Use `{}`.\n{},",
                variant.model.model.name, variant.name
            )?;
        }
        let parser = crate::targets::rust::enum_parser(
            ty,
            std::iter::once(("auto", "Auto")).chain(
                target
                    .variants
                    .iter()
                    .map(|variant| (variant.model.model.name.as_str(), variant.name.as_str())),
            ),
        );
        writeln!(
            rust,
            "}}\n\n{parser}\n\nimpl {ty} {{\nconst VARIANTS: &[(Self,QrfVariant)] = &["
        )?;
        for variant in &target.variants {
            writeln!(
                rust,
                "(Self::{}, QrfVariant {{ forest: {}, predictors: &{:?} }}),",
                variant.name, variant.index, variant.predictors,
            )?;
        }
        writeln!(
            rust,
            "];\n}}\n\nconst {static_name}_SELECTION:&[(u64,usize)] = &{:?};",
            target.rows
        )?;
        writeln!(
            rust,
            "\nfn map_{method}(prediction: QrfPrediction) -> {result} {{ let mut values = prediction.values(); {result} {{"
        )?;
        for field in fields {
            writeln!(
                rust,
                "{}: values.next().expect(\"generated QRF result field\"),",
                field.name
            )?;
        }
        rust.push_str("}}\n");
        writeln!(
            rust,
            "\nimpl QrfCollection {{\n\
             /// Prepare a `{name}` prediction for one observation.\n\
             pub fn prepare_{method}(&self, ptf: {ty}, inputs: &QrfInputs) -> io::Result<PreparedQrf<{ty},{result}>> {{\n\
                 let inputs = inputs.values();\n\
                 let (ptf, variant) = select_variant(ptf as usize, &inputs, {ty}::VARIANTS, {static_name}_SELECTION, {name:?})?;\n\
                 self.0.prepare(ptf, variant, QRF_{key}, PREDICTORS, &inputs, map_{method})\n\
             }}\n\n\
             /// Prepare `{name}` predictions using one model for the entire batch.\n\
             pub fn prepare_{method}_batch<'a>(&self, ptf: {ty}, inputs: QrfBatchInputs<'a>) -> io::Result<PreparedQrfBatch<'a,{ty},{result}>> {{\n\
                 let inputs = inputs.values();\n\
                 let (ptf, variant) = select_variant(ptf as usize, &inputs, {ty}::VARIANTS, {static_name}_SELECTION, {name:?})?;\n\
                 self.0.prepare_batch(ptf, variant, QRF_{key}, PREDICTORS, &inputs, map_{method})\n\
             }}\n\
             }}"
        )?;
    }
    Ok(rust)
}
