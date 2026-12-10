//! Specification verification through the public model APIs.

use crate::{
    model::{CompiledFunction, CompiledInput, CompiledVerificationCase, ToleranceSource},
    neural::public::{Files, file},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    fs,
    path::Path,
};

fn rust_uses_inline_cases(function: &CompiledFunction) -> bool {
    function.entry.slug == "szabo_weynants_weber2021" && function.entry.spec.qrf_selection.is_some()
}

fn case_values(case: &CompiledVerificationCase, separator: &str) -> (String, String) {
    let inputs = case
        .inputs
        .iter()
        .map(|value| match value {
            CompiledInput::Number(n) => format!("{n:?}"),
            _ => unreachable!("QRF accepts numeric inputs"),
        })
        .collect::<Vec<_>>()
        .join(separator);
    let expected = case
        .expected
        .iter()
        .map(|v| format!("{v:?}"))
        .collect::<Vec<_>>()
        .join(separator);
    (inputs, expected)
}

/// Write target-native literals from the same ordered verification rows.
pub(crate) fn prepare(root: &Path, functions: &[CompiledFunction]) -> anyhow::Result<()> {
    let rust = root.join("targets/ptfkit-rs/src/model_cases");
    let native = root.join("targets/ptfkit-native/tests/prepared");
    let python = root.join("targets/ptfkit-py/tests/prepared");
    for dir in [&native, &python] {
        fs::create_dir_all(dir)?;
    }
    let mut prepared = BTreeSet::new();
    for (slug, group) in crate::targets::group_by_source(functions) {
        let mut python_cases = BTreeMap::new();
        for resolved in group {
            let function = &resolved.entry.spec.functions[resolved.function_index];
            if !super::enabled(function) {
                continue;
            }
            let name = &function.public_api.name;
            let mut rs = (!rust_uses_inline_cases(resolved)).then(|| String::from("[\n"));
            let mut c = String::new();
            let mut rows = Vec::new();
            for (case, spec) in resolved
                .verification_cases
                .iter()
                .zip(&function.verification_cases)
            {
                let (x, y) = case_values(case, ",");
                let id = &case.id;
                if let Some(rs) = &mut rs {
                    writeln!(rs, "({id:?}, [{x}], [{y}]),")?;
                }
                writeln!(c, "{{{id:?}, {{{x}}}, {{{y}}}}},")?;
                rows.push((&spec.id, &spec.inputs, &spec.expected));
            }
            let path = native.join(format!("{name}.inc"));
            fs::write(&path, c)?;
            prepared.insert(path);
            if let Some(mut rs) = rs {
                rs.push_str("]\n");
                fs::create_dir_all(&rust)?;
                let path = rust.join(format!("{name}.rs"));
                fs::write(&path, rs)?;
                prepared.insert(path);
            }
            python_cases.insert(name, rows);
        }
        if !python_cases.is_empty() {
            let path = python.join(format!("{slug}.json"));
            fs::write(&path, serde_json::to_vec(&python_cases)?)?;
            prepared.insert(path);
        }
    }
    for dir in [rust, native, python]
        .into_iter()
        .filter(|dir| dir.is_dir())
    {
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if path.is_file() && !prepared.contains(&path) {
                fs::remove_file(path)?;
            }
        }
    }
    Ok(())
}

pub(crate) fn render(functions: &[CompiledFunction]) -> (Files, Vec<crate::output::GeneratedFile>) {
    let functions = functions
        .iter()
        .filter(|f| super::enabled(&f.entry.spec.functions[f.function_index]))
        .cloned()
        .collect::<Vec<_>>();
    const EMPTY_RUST_MODULE: &str = "\n#[cfg(test)]\nmod qrf_verification {\n";
    let mut files = Files::default();
    let mut rust_tests = BTreeMap::new();
    for (slug, functions) in crate::targets::group_by_source(&functions) {
        let mut rust = String::from(EMPTY_RUST_MODULE);
        let mut c_helpers = format!(
            "#include <ptfkit/{slug}.h>\n#include \"support/close_enough.h\"\n#include \"support/qrf.h\"\n"
        );
        let mut cpp_helpers = format!(
            "#include \"support/close_enough.h\"\n#include \"support/qrf.h\"\nimport ptfkit.{slug};\n"
        );
        let mut c = format!(
            "int main(void) {{\nconst char *directory=ptfkit_qrf_test_directory({slug:?});\nif(!directory){{return 77;}}\n\n",
        );
        let mut cpp = format!(
            "int main(){{\nconst char *directory=ptfkit_qrf_test_directory({slug:?});\nif(!directory){{return 77;}}\n\n",
        );
        let api = super::native::api_name(&functions[0].entry);
        let class = api.map(|api| {
            use convert_case::{Case, Casing as _};
            api.to_case(Case::Pascal)
        });
        if let (Some(api), Some(class)) = (api, &class) {
            writeln!(
                c,
                "ptfkit_{api} *collection;\nif (ptfkit_{api}_from_dir(directory, &collection) != PTFKIT_MODEL_OK) {{\nreturn 1;\n}}\n"
            )
            .unwrap();
            writeln!(
                cpp,
                "auto collection = ptfkit::{class}::from_dir(directory);\n"
            )
            .unwrap();
        }
        let mut comparisons = BTreeMap::new();
        let mut rust_checks = BTreeMap::new();
        for resolved in functions {
            let function = &resolved.entry.spec.functions[resolved.function_index];
            let binding = function
                .implementation
                .as_ref()
                .unwrap()
                .qrf_model
                .as_ref()
                .unwrap();
            let model = &binding.name;
            let name = &function.public_api.name;
            let ty = function.result_class().unwrap();
            let ct = crate::targets::c_result_name(ty);
            let ni = function.inputs.len();
            let no = function.outputs.fields().len();
            let args = (0..ni)
                .map(|i| format!("x[{i}]"))
                .collect::<Vec<_>>()
                .join(",");
            let rust_cases = rust_uses_inline_cases(resolved);
            let rust = if rust_cases {
                rust_tests
                    .entry(format!("qrf_{}.rs", model.to_ascii_lowercase()))
                    .or_insert_with(|| {
                        format!(
                            r#"
// Each test binary uses the checks for its own model.
#[allow(dead_code)]
#[path = "support/qrf_{slug}.rs"]
mod support;

use support::collection;

"#
                        )
                    })
            } else {
                &mut rust
            };
            if let Some(selection) = &resolved.entry.spec.qrf_selection {
                let target = binding.target.as_deref().expect("validated QRF target");
                let (method, ty) = super::selection::target_names(target);
                let variant = super::selection::variant_name(target, model);
                let required = selection
                    .required_predictors
                    .iter()
                    .map(|name| {
                        function
                            .inputs
                            .iter()
                            .position(|input| input.name() == name)
                            .map_or_else(|| "0.0".to_owned(), |index| format!("x[{index}]"))
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                let optional = function
                    .inputs
                    .iter()
                    .enumerate()
                    .filter(|(_, input)| {
                        !selection
                            .required_predictors
                            .iter()
                            .any(|name| input.name() == name)
                    })
                    .map(|(index, input)| format!(".with_{}(x[{index}])", input.name()))
                    .collect::<String>();
                if rust_cases {
                    writeln!(rust, "#[rstest::rstest]").unwrap();
                    for case in &resolved.verification_cases {
                        let description: String = case
                            .id
                            .chars()
                            .map(|ch| {
                                if ch.is_ascii_alphanumeric() {
                                    ch.to_ascii_lowercase()
                                } else {
                                    '_'
                                }
                            })
                            .collect();
                        let (x, y) = case_values(case, ", ");
                        writeln!(rust, "#[case::yaml_{description}([{x}], [{y}])]").unwrap();
                    }
                    writeln!(
                        rust,
                        r#"#[ignore = "requires PTFKIT_EUPTF2_WEIGHTS_DIR"]
                        fn {name}(
                            collection: &ptfkit::{slug}::QrfCollection,
                            #[case] x: [f64; {ni}],
                            #[case] y: [f64; {no}],
                        ) {{
                            let soil = ptfkit::{slug}::QrfInputs::new({required}){optional};
                            let result = collection.prepare_{method}(ptfkit::{slug}::{ty}::{variant}, &soil)
                                .unwrap().calc().unwrap();"#
                    )
                    .unwrap();
                } else {
                    writeln!(rust,"#[test] fn {name}(){{let Some(directory)=crate::test_support::qrf_weights_dir({slug:?}) else{{return;}};let collection=super::QrfCollection::from_dir(directory);for (id,x,y) in include!(\"model_cases/{name}.rs\"){{let soil=super::QrfInputs::new({required}){optional};let result=collection.prepare_{method}(super::{ty}::{variant},&soil).unwrap().calc().unwrap();").unwrap();
                }
            } else {
                writeln!(rust,"#[test] fn {name}(){{let Some(directory)=crate::test_support::qrf_weights_dir({slug:?}) else{{return;}};let model=super::QrfModel::from_dir(directory,{model:?}).unwrap();for (id,x,y) in include!(\"model_cases/{name}.rs\"){{let result=model.{name}({args}).unwrap();").unwrap();
            }
            let table = format!(
                "{{static const struct{{const char *id;double x[{ni}],y[{no}];}}cases[]={{\n#include \"../prepared/{name}.inc\"\n}};\n\n"
            );
            c.push_str(&table);
            cpp.push_str(&table);
            if let (Some(api), Some(class), Some(selection)) =
                (api, &class, &resolved.entry.spec.qrf_selection)
            {
                let target = binding.target.as_deref().expect("validated QRF target");
                let (method, ty) = super::selection::target_names(target);
                let variant = super::selection::variant_name(target, model);
                let choice = format!("PTFKIT_{api}_{method}_{variant}").to_ascii_uppercase();
                let prepared = format!("ptfkit_{api}_{method}_prepared");
                writeln!(
                    c,
                    "for(size_t i=0;i<sizeof(cases)/sizeof(cases[0]);i++){{\n\
                     const double *x=cases[i].x,*y=cases[i].y;\n\
                     const char *id=cases[i].id;\n\
                     ptfkit_{api}_inputs soil = {{0}};"
                )
                .unwrap();
                writeln!(
                    cpp,
                    "for(const auto &row:cases){{\n\
                     const auto &x=row.x;const auto &y=row.y;const char *id=row.id;\n\
                     ptfkit::{class}Inputs soil{{}};"
                )
                .unwrap();
                for (i, input) in function.inputs.iter().enumerate() {
                    let name = input.name();
                    if selection
                        .required_predictors
                        .iter()
                        .any(|field| field == name)
                    {
                        writeln!(c, "soil.{name} = x[{i}];").unwrap();
                    } else {
                        writeln!(
                            c,
                            "soil.{name}.present = true;\nsoil.{name}.value = x[{i}];"
                        )
                        .unwrap();
                    }
                    writeln!(cpp, "soil.{name} = x[{i}];").unwrap();
                }
                writeln!(
                    c,
                    "\n{prepared} *prepared;\n\
                     ptfkit_qrf_error error;\n\
                     if (ptfkit_{api}_prepare_{method}(collection,{choice},&soil,&prepared,&error) != PTFKIT_MODEL_OK) {{\n\
                     fprintf(stderr,\"%s: %s\\n\",id,error.message);\n\
                     return 1;\n}}\n\n\
                     {ct} result;\n\
                     ptfkit_model_status status={prepared}_calc(prepared,&result);\n\
                     {prepared}_free(prepared);\n\
                     if (status != PTFKIT_MODEL_OK) {{\nreturn 1;\n}}"
                )
                .unwrap();
                writeln!(
                    cpp,
                    "\nconst auto result=collection.prepare_{method}(ptfkit::{class}::{ty}::{variant},soil).calc();"
                )
                .unwrap();
            } else {
                writeln!(
                c,
                "ptfkit_qrf_model *model;\n\
                 if (ptfkit_qrf_from_dir(directory,{slug:?},{model:?},&model) != PTFKIT_MODEL_OK) {{\n\
                 return 1;\n\
                 }}\n\n\
                 for(size_t i=0;i<sizeof(cases)/sizeof(cases[0]);i++){{\n\
                 const double *x=cases[i].x,*y=cases[i].y;\n\
                 const char *id=cases[i].id;\n\
                 {ct} result;\n\
                 if ({name}(model,{args},&result) != PTFKIT_MODEL_OK) {{\n\
                 return 1;\n\
                 }}\n"
            )
            .unwrap();
                writeln!(cpp,"const auto model=ptfkit::{slug}_qrf::Model::from_dir(directory,{model:?});\nfor(const auto &row:cases){{const auto &x=row.x;const auto &y=row.y;const char *id=row.id;const auto result=model.{name}({args});").unwrap();
            }
            let mut fields = Vec::new();
            for (i, (field, tolerance)) in function
                .outputs
                .fields()
                .iter()
                .zip(&resolved.output_tolerances)
                .enumerate()
            {
                let source = match &tolerance.source {
                    ToleranceSource::Registry => "registry".to_owned(),
                    ToleranceSource::SourceOverride(location) => {
                        format!("source override: {location}")
                    }
                };
                let args = format!(
                    "result.{}, y[{i}], {:?}, {:?}, {:?}, {:?}, {source:?}",
                    field.name,
                    tolerance.absolute,
                    tolerance.relative,
                    tolerance.quantity,
                    tolerance.unit
                );
                fields.push(args);
            }
            let next = comparisons.len();
            let helper=comparisons.entry((ty.to_owned(),ct.clone(),fields.clone())).or_insert_with(||{
                let helper=format!("check_fields_{next}");
                // Use the entire field/tolerance contract: overrides can vary between methods returning the same record.
                writeln!(c_helpers,"static void {helper}({ct} result,const double *y,const char *id){{").unwrap();
                writeln!(cpp_helpers,"static void {helper}(const ptfkit::{ty} &result,const double *y,const char *id){{").unwrap();
                for args in &fields {
                    let assertion=format!("assert_close({args},id);\n");
                    c_helpers.push_str(&assertion);
                    cpp_helpers.push_str(&assertion);
                }
                c_helpers.push_str("}\n\n");
                cpp_helpers.push_str("}\n\n");
                helper
            });
            if rust_cases {
                rust_checks.entry(helper.clone()).or_insert_with(|| {
                    let mut check = format!(
                        "pub(crate) fn {helper}(result: ptfkit::{slug}::{ty}, expected: [f64; {no}]) {{\n"
                    );
                    for (i, (field, tolerance)) in function.outputs.fields().iter()
                        .zip(&resolved.output_tolerances).enumerate()
                    {
                        writeln!(
                            check,
                            "assertables::assert_in_delta!(result.{}, expected[{i}], resolved_tolerance(expected[{i}], {:?}, {:?}));",
                            field.name, tolerance.absolute, tolerance.relative
                        ).unwrap();
                    }
                    check.push_str("}\n\n");
                    check
                });
                writeln!(rust, "support::{helper}(result,y);").unwrap();
            } else {
                for args in &fields {
                    writeln!(
                        rust,
                        "crate::test_support::compare::assert_case_close({args},id);"
                    )
                    .unwrap();
                }
            }
            writeln!(c, "{helper}(result,y,id);").unwrap();
            writeln!(cpp, "{helper}(result,y,id);").unwrap();
            if rust_cases {
                rust.push_str("}\n\n");
            } else {
                rust.push_str("}}\n\n");
            }
            if api.is_some() {
                c.push_str("}}\n\n");
            } else {
                c.push_str("}\n\nptfkit_qrf_free(model);\n}\n\n");
            }
            cpp.push_str("}}\n\n");
        }
        if !rust_checks.is_empty() {
            let mut support = format!(
                r#"
#[path = "../../src/test_support/compare.rs"]
mod compare;

use compare::resolved_tolerance;

#[rstest::fixture]
#[once]
pub(crate) fn collection() -> ptfkit::{slug}::QrfCollection {{
    let directory = std::env::var_os("PTFKIT_EUPTF2_WEIGHTS_DIR")
        .expect("set PTFKIT_EUPTF2_WEIGHTS_DIR to the pinned EU-PTF v2 weights directory");
    ptfkit::{slug}::QrfCollection::from_dir(directory)
}}

"#
            );
            for check in rust_checks.into_values() {
                support.push_str(&check);
            }
            rust_tests.insert(format!("support/qrf_{slug}.rs"), support);
        }
        if rust != EMPTY_RUST_MODULE {
            rust.push_str("}\n");
            files.rust.push(file(format!("{slug}.rs"), "", rust));
        }
        if let Some(api) = api {
            writeln!(c, "ptfkit_{api}_free(collection);").unwrap();
        }
        c.push_str("return 0;}\n");
        cpp.push_str("return 0;}\n");
        files.c_tests.push(file(
            format!("qrf_{slug}.c"),
            "/* @generated by ptfkit-codegen; DO NOT EDIT. */\n",
            c_helpers + &c,
        ));
        files.cpp_tests.push(file(
            format!("qrf_{slug}.cpp"),
            "/* @generated by ptfkit-codegen; DO NOT EDIT. */\n",
            cpp_helpers + &cpp,
        ));
    }
    let rust_tests = rust_tests
        .into_iter()
        .map(|(path, body)| file(path, "// @generated by ptfkit-codegen; DO NOT EDIT.", body))
        .collect();
    (files, rust_tests)
}
