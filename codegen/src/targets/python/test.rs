use std::collections::BTreeMap;

use crate::{
    model::{CompiledFunction, PythonGeneration},
    output::GeneratedFile,
    targets::Tolerances,
};

use super::{WRAPPER_HEADER, natural_sort_key, syntax::Module};

pub(in crate::targets) fn render(
    functions: &[CompiledFunction],
    tolerances: &Tolerances,
) -> Vec<GeneratedFile> {
    crate::targets::group_by_source(functions)
        .into_iter()
        .filter_map(|(slug, functions)| {
            (functions[0].entry.spec.generation.public_python == PythonGeneration::Generated).then(
                || {
                    GeneratedFile::new(
                        format!("tests/test_{slug}.py").into(),
                        module_source(slug, &functions, tolerances),
                    )
                },
            )
        })
        .collect()
}

fn module_source(slug: &str, functions: &[&CompiledFunction], tolerances: &Tolerances) -> String {
    let model_class = crate::neural::public::model_class(&functions[0].entry);
    let mut imports = Vec::new();
    for resolved in functions {
        let function = &resolved.entry.spec.functions[resolved.function_index];
        if crate::neural::public::enabled(function) {
            imports.extend([model_class.clone(), "Estimate".into()]);
        } else if !crate::qrf::enabled(function) {
            imports.push(function.public_api.name.clone());
        }
        if let Some(binding) = qrf_binding(resolved) {
            imports.extend([
                "QrfCollection".to_string(),
                "QrfInputs".to_string(),
                binding.selector,
            ]);
        }
        if let Some(result_class) = function.result_class() {
            imports.push(result_class.into());
        }
        for input in &function.inputs {
            if let Some(enum_type) = input.enum_type()
                && !enum_type.is_shared()
            {
                imports.push(enum_type.enum_type.name.clone());
            }
        }
    }
    let qrf = functions
        .iter()
        .any(|f| crate::qrf::enabled(&f.entry.spec.functions[f.function_index]));
    if qrf && functions[0].entry.spec.qrf_selection.is_none() {
        imports.push("QrfModel".into());
    }
    imports.sort_by_key(|name| natural_sort_key(name));
    imports.dedup();
    let mut module = Module::new(WRAPPER_HEADER);
    module.line("\nfrom __future__ import annotations");
    module.blank_line();
    module.line("import pytest");
    module.blank_line();
    let mut helpers = vec!["VerificationCases"];
    if qrf {
        helpers.extend(["for_qrf_model", "qrf_model"]);
    }
    module.line("import _tolerances as tol");
    helpers.sort_unstable();
    module.import("_helpers", helpers.join(", "));
    let shared = functions
        .iter()
        .flat_map(|resolved| &resolved.entry.spec.functions[resolved.function_index].inputs)
        .filter_map(|input| {
            input
                .enum_type()
                .and_then(|definition| definition.shared_document())
        })
        .collect::<std::collections::BTreeSet<_>>();
    for document in shared {
        module.import("ptfkit", format!("{document} as _{document}"));
    }
    module.import(&format!("ptfkit.{slug}"), imports.join(", "));
    module.blank_line();
    module.blank_line();
    if qrf {
        let class = qrf_class(functions[0]);
        module.line("@pytest.fixture(scope='module', name='model')");
        module.line(format_args!("def _model() -> {class}:"));
        module.indented(|writer| writer.line(format_args!("return qrf_model({class}, {slug:?})")));
        module.blank_line();
        module.blank_line();
    }
    let mut record_tables = BTreeMap::new();
    for (index, resolved) in functions.iter().enumerate() {
        if index > 0 {
            module.blank_line();
            module.blank_line();
        }
        let spec = &resolved.entry.spec.functions[resolved.function_index];
        let fields = spec
            .outputs
            .fields()
            .iter()
            .zip(&resolved.output_tolerances)
            .map(|(field, policy)| format!("'{}': tol.{}", field.name, tolerances.name(policy)))
            .collect::<Vec<_>>()
            .join(", ");
        let policies = format!("{{{fields}}}");
        let table = if spec.result_class().is_some() {
            record_tables.entry(policies).or_insert_with_key(|fields| {
                let name = format!("TOLERANCES_{}", spec.public_api.name.to_ascii_uppercase());
                module.assignment(&name, fields);
                module.blank_line();
                name
            })
        } else {
            &policies
        };
        function_source(&mut module, resolved, &model_class, table);
    }
    module.into_string()
}

struct QrfBinding {
    method: String,
    selector: String,
    variant: String,
}

fn qrf_binding(resolved: &CompiledFunction) -> Option<QrfBinding> {
    resolved.entry.spec.qrf_selection.as_ref()?;
    let function = &resolved.entry.spec.functions[resolved.function_index];
    let model = function.implementation.as_ref()?.qrf_model.as_ref()?;
    let target = model.target.as_deref()?;
    let (method, selector) = crate::qrf::target_names(target);
    let variant = crate::qrf::variant_name(target, &model.name).to_ascii_uppercase();
    Some(QrfBinding {
        method,
        selector,
        variant,
    })
}

fn qrf_class(resolved: &CompiledFunction) -> &'static str {
    if resolved.entry.spec.qrf_selection.is_some() {
        "QrfCollection"
    } else {
        "QrfModel"
    }
}

fn qrf_test_fixture(module: &mut Module, resolved: &CompiledFunction) -> String {
    let function = &resolved.entry.spec.functions[resolved.function_index];
    if !crate::qrf::enabled(function) {
        return String::new();
    }
    let forest = &function
        .implementation
        .as_ref()
        .unwrap()
        .qrf_model
        .as_ref()
        .unwrap()
        .name;
    module.line("@pytest.mark.qrf");
    module.line(format_args!("@for_qrf_model({forest:?})"));
    format!("model: {}, ", qrf_class(resolved))
}

fn prepared_qrf_call(resolved: &CompiledFunction, out: &str) -> Option<String> {
    let QrfBinding {
        method,
        selector,
        variant,
    } = qrf_binding(resolved)?;
    Some(format!(
        "model.prepare_{method}({selector}.{variant}, QrfInputs(**inputs)).calc({out})",
    ))
}

fn function_source(
    module: &mut Module,
    resolved: &CompiledFunction,
    model_class: &str,
    table: &str,
) {
    let function = &resolved.entry.spec.functions[resolved.function_index];
    let method = crate::neural::public::enabled(function);
    let name = &function.public_api.name;
    let qrf = crate::qrf::enabled(function);
    let callable = if qrf {
        format!("model.{name}")
    } else if method {
        format!("{model_class}().{name}")
    } else {
        name.clone()
    };
    let cases_name = format!("CASES_{}", function.public_api.name.to_ascii_uppercase());
    let file = format!("{}.yaml", resolved.entry.slug);
    let parsers = function
        .inputs
        .iter()
        .filter_map(|input| {
            let definition = input.enum_type()?;
            let enum_name = super::wrapper::enum_type_name(&definition.enum_type);
            Some(format!("{:?}: {enum_name}.from_string", input.name()))
        })
        .collect::<Vec<_>>()
        .join(", ");
    let estimate = if method {
        ", estimate=Estimate.from_string"
    } else {
        ""
    };
    let result_type = function
        .result_class()
        .map(|name| format!(", result_type={name}"))
        .unwrap_or_default();
    module.assignment(
            &cases_name,
            format!(
                "VerificationCases({file:?}, {:?}{result_type}, tolerances={table}, parsers={{{parsers}}}{estimate})",
                function.name
            ),
        );
    module.blank_line();
    module.blank_line();
    let input_value_type = if function
        .inputs
        .iter()
        .any(|input| input.enum_type().is_some())
    {
        "object"
    } else {
        "float"
    };
    let (mode_param, mode_type, mode_arg) = if method {
        (
            ", 'estimate'",
            ", estimate: Estimate",
            ", estimate=estimate",
        )
    } else {
        ("", "", "")
    };
    let fixture = qrf_test_fixture(module, resolved);
    module.line(format_args!(
        "@pytest.mark.parametrize(('inputs', 'expected'{mode_param}), {cases_name}.params())"
    ));
    module.line(format_args!(
        "def test_{name}_verification({fixture}inputs: dict[str, {input_value_type}], expected: dict[str, float]{mode_type}):"
    ));
    module.indented(|writer| {
        if let Some(prepared) = prepared_qrf_call(resolved, "") {
            writer.line(format_args!("result = {prepared}"));
        } else if function
            .inputs
            .iter()
            .any(|input| input.enum_type().is_some())
        {
            writer.line(format_args!(
                "result = {callable}(**inputs{mode_arg})  # ty: ignore[no-matching-overload]"
            ));
        } else {
            writer.line(format_args!("result = {callable}(**inputs{mode_arg})"));
        }
        writer.blank_line();
        writer.line(format_args!("{cases_name}.assert_result(result, expected)"));
    });
    module.blank_line();
    module.blank_line();
    let fixture = qrf_test_fixture(module, resolved);
    module.line("@pytest.mark.parametrize('use_out', [False, True], ids=['array', 'out'])");
    module.line(format_args!(
        "def test_{name}_vector({fixture}*, use_out: bool):"
    ));
    module.indented(|writer| {
        writer.line(format_args!(
            "inputs, expected, out = {cases_name}.vector(use_out=use_out)"
        ));
        let call = prepared_qrf_call(resolved, "out=out")
            .unwrap_or_else(|| format!("{callable}(**inputs, out=out)"));
        writer.line(format_args!("result = {call}"));
        writer.blank_line();
        writer.line(format_args!(
            "{cases_name}.assert_vector_result(result, expected, out)"
        ));
    });
}
