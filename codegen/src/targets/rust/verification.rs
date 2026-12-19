use std::collections::BTreeMap;

use crate::{
    model::{CompiledFunction, Output},
    output::GeneratedFile,
    targets::Tolerances,
};

#[cfg(test)]
pub(in crate::targets) fn render(
    functions: &[CompiledFunction],
    tolerances: &Tolerances,
) -> Vec<GeneratedFile> {
    let mut files = local(functions, tolerances);
    files.push(registry(&crate::targets::formula_metadata(functions)));
    files
}

pub(in crate::targets) fn local(
    functions: &[CompiledFunction],
    tolerances: &Tolerances,
) -> Vec<GeneratedFile> {
    let mut modules = BTreeMap::<_, Vec<_>>::new();
    for function in functions {
        let slug = &function.entry.slug;
        modules
            .entry(slug)
            .or_default()
            .push(render_function(function, tolerances));
    }

    let mut files = Vec::new();
    for (slug, callbacks) in modules {
        files.push(GeneratedFile::new(
            format!("verification/generated/{slug}.rs").into(),
            format!(
                "{}\nuse crate::{{Case, tolerances as tol}};\n\n{}\n",
                super::HEADER,
                callbacks.join("\n\n")
            ),
        ));
    }

    files
}

pub(in crate::targets) fn registry(sources: &[crate::targets::Source]) -> GeneratedFile {
    let mut registry = format!(
        "{}\nuse crate::suite::{{Suite, function}};\n\n",
        super::HEADER
    );
    let mut suites = Vec::new();
    for source in sources {
        if source.callbacks.is_empty() {
            continue;
        }
        let slug = &source.slug;
        registry.push_str(&format!("mod {slug};\n"));
        let file = format!("{slug}.yaml");
        let functions = source
            .callbacks
            .iter()
            .map(|(name, weights)| {
                let options = if *weights { ", with_weights" } else { "" };
                format!("function!({slug}::{name}{options})")
            })
            .collect::<Vec<_>>()
            .join(", ");
        suites.push(format!(
            "Suite {{ file: {file:?}, functions: &[{functions}], }}"
        ));
    }
    let suites = suites.join(", ");
    registry.push_str(&format!(
        "\npub(super) const SUITES: &[Suite] = &[{suites}];\n"
    ));
    GeneratedFile::new("verification/generated/mod.rs".into(), registry)
}

fn render_function(function: &CompiledFunction, tolerances: &Tolerances) -> String {
    let spec = &function.entry.spec.functions[function.function_index];
    let call = &spec.name;
    let slug = &function.entry.slug;
    let mut inputs = spec
        .inputs
        .iter()
        .map(|input| {
            let name = input.name();
            let method = if input.enum_type().is_some() {
                "choice"
            } else {
                "input"
            };
            format!("case.{method}({name:?})?")
        })
        .collect::<Vec<_>>();
    let assertions = spec
        .outputs
        .fields()
        .iter()
        .zip(&function.output_tolerances)
        .map(|(field, tolerance)| {
            let name = &field.name;
            let actual = match &function.core.output {
                Output::Scalar => "result".to_owned(),
                Output::Struct(_) => format!("result.{name}"),
            };
            let policy = tolerances.name(tolerance);
            format!("case.check_expected({name:?}, {actual}, tol::{policy})?;")
        });
    let checks = assertions.collect::<Vec<_>>().join("\n");
    if crate::qrf::enabled(spec) {
        let binding = spec
            .implementation
            .as_ref()
            .unwrap()
            .qrf_model
            .as_ref()
            .unwrap();
        let model = &binding.name;
        let (load, calculate) = if let Some(selection) = &function.entry.spec.qrf_selection {
            let target = binding.target.as_deref().unwrap();
            let (method, ty) = crate::qrf::target_names(target);
            let variant = crate::qrf::variant_name(target, model);
            let required = selection
                .required_predictors
                .iter()
                .map(|name| {
                    if spec.inputs.iter().any(|input| input.name() == name) {
                        format!("case.input({name:?})?")
                    } else {
                        "0.0".to_owned()
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            let optional = spec
                .inputs
                .iter()
                .filter_map(|input| {
                    let name = input.name();
                    (!selection
                        .required_predictors
                        .iter()
                        .any(|required| required == name))
                    .then(|| format!(".with_{name}(case.input({name:?})?)"))
                })
                .collect::<String>();
            (
                format!("crate::weights_directory({slug:?}).map(ptfkit::{slug}::QrfCollection::from_dir)"),
                format!("let soil = ptfkit::{slug}::QrfInputs::new({required}){optional};\n\
                         let result = model.prepare_{method}(ptfkit::{slug}::{ty}::{variant}, &soil)
                         .map_err(|error| error.to_string())?.calc().map_err(|error| error.to_string())?;"),
            )
        } else {
            let inputs = inputs.join(", ");
            (
                format!(
                    "crate::weights_directory({slug:?}).and_then(|directory| ptfkit::{slug}::QrfModel::from_dir(directory, {model:?}))"
                ),
                format!("let result = model.{call}({inputs}).map_err(|error| error.to_string())?;"),
            )
        };
        return format!(
            "pub(super) fn {call}(group: &mut crate::runner::Group) {{\n\
             let model = std::cell::LazyCell::new(|| {load});\n\n\
             group.run(|case: &Case| {{\n\
             let model = model.as_ref().map_err(|error| error.to_string())?;\n\
             {calculate}\n\n{checks}\n\nOk(())\n}});\n}}"
        );
    }
    let run = if crate::neural::public::enabled(spec) {
        let class = crate::neural::public::model_class(&function.entry);
        inputs.push("case.estimate()?".to_owned());
        let inputs = inputs.join(", ");
        format!(
            "let model = ptfkit::{slug}::{class}::builtin().map_err(|error| error.to_string())?;\n\
                 let result = model.{call}({inputs}).map_err(|error| error.to_string())?;"
        )
    } else {
        let inputs = inputs.join(", ");
        format!("let result = ptfkit::{slug}::{call}({inputs});")
    };
    format!(
        "pub(super) fn {call}(case: &Case) -> Result<(), String> {{\n{run}\n\n{checks}\n\nOk(())\n}}"
    )
}
