//! Specification verification through the public model APIs.
use crate::{
    model::{CompiledFunction, CompiledInput, ToleranceSource},
    neural::public::{Files, file},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    fs,
    path::Path,
};

/// Write target-native literals from the same ordered verification rows.
pub(crate) fn prepare(root: &Path, functions: &[CompiledFunction]) -> anyhow::Result<()> {
    let rust = root.join("targets/ptfkit-rs/src/model_cases");
    let native = root.join("targets/ptfkit-native/tests/prepared");
    let python = root.join("targets/ptfkit-py/tests/prepared");
    for dir in [&rust, &native, &python] {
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
            let mut rs = String::from("[\n");
            let mut c = String::new();
            let mut rows = Vec::new();
            for (case, spec) in resolved
                .verification_cases
                .iter()
                .zip(&function.verification_cases)
            {
                let x = case
                    .inputs
                    .iter()
                    .map(|value| match value {
                        CompiledInput::Number(n) => format!("{n:?}"),
                        _ => unreachable!("QRF accepts numeric inputs"),
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                let y = case
                    .expected
                    .iter()
                    .map(|v| format!("{v:?}"))
                    .collect::<Vec<_>>()
                    .join(",");
                let id = &case.id;
                writeln!(rs, "({id:?}, [{x}], [{y}]),")?;
                writeln!(c, "{{{id:?}, {{{x}}}, {{{y}}}}},")?;
                rows.push((&spec.id, &spec.inputs, &spec.expected));
            }
            rs.push_str("]\n");
            for (path, contents) in [
                (rust.join(format!("{name}.rs")), rs),
                (native.join(format!("{name}.inc")), c),
            ] {
                fs::write(&path, contents)?;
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
    for dir in [rust, native, python] {
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if path.is_file() && !prepared.contains(&path) {
                fs::remove_file(path)?;
            }
        }
    }
    Ok(())
}

pub(crate) fn render(functions: &[CompiledFunction]) -> Files {
    let functions = functions
        .iter()
        .filter(|f| super::enabled(&f.entry.spec.functions[f.function_index]))
        .cloned()
        .collect::<Vec<_>>();
    let mut files = Files::default();
    for (slug, functions) in crate::targets::group_by_source(&functions) {
        let mut rust = String::from("\n#[cfg(test)]\nmod qrf_verification {\n");
        let mut c_helpers =
            format!("#include <ptfkit/{slug}.h>\n#include \"support/close_enough.h\"\n");
        let mut cpp_helpers =
            format!("#include \"support/close_enough.h\"\nimport ptfkit.{slug};\n");
        let mut c = String::from("int main(void) {\n");
        let mut cpp = String::from("int main(){\n");
        let mut comparisons = BTreeMap::new();
        let mut rust_helpers = String::new();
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
            let ct = binding.c_result.clone().unwrap_or_else(|| {
                format!(
                    "ptfkit_{}",
                    convert_case::Casing::to_case(&ty, convert_case::Case::Snake)
                )
            });
            let ni = function.inputs.len();
            let no = function.outputs.fields().len();
            let args = (0..ni)
                .map(|i| format!("x[{i}]"))
                .collect::<Vec<_>>()
                .join(",");
            writeln!(rust,"#[test] fn {name}(){{let model=crate::models::Euptf2Model::builtin({model:?}).unwrap();for (id,x,y) in include!(\"model_cases/{name}.rs\"){{let result=model.{name}({args}).unwrap();").unwrap();
            let table = format!(
                "{{static const struct{{const char *id;double x[{ni}],y[{no}];}}cases[]={{\n#include \"../prepared/{name}.inc\"\n}};"
            );
            c.push_str(&table);
            cpp.push_str(&table);
            writeln!(c,"const ptfkit_euptf2_model *model=ptfkit_euptf2_builtin({model:?});for(size_t i=0;i<sizeof(cases)/sizeof(cases[0]);i++){{const double *x=cases[i].x,*y=cases[i].y;const char *id=cases[i].id;{ct} result;if({name}(model,{args},&result)!=PTFKIT_MODEL_OK)return 1;").unwrap();
            writeln!(cpp,"const auto model=ptfkit::Euptf2Model::builtin({model:?});for(const auto &row:cases){{const auto &x=row.x;const auto &y=row.y;const char *id=row.id;const auto result=model.{name}({args});").unwrap();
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
                let mut rs=format!("fn {helper}(result: super::{ty},y:&[f64;{no}],id:&str){{\n");
                writeln!(c_helpers,"static void {helper}({ct} result,const double *y,const char *id){{").unwrap();
                writeln!(cpp_helpers,"static void {helper}(const ptfkit::{ty} &result,const double *y,const char *id){{").unwrap();
                for args in &fields {
                    writeln!(rs,"crate::test_support::assert_case_close({args},id);").unwrap();
                    let assertion=format!("assert_close({args},id);\n");
                    c_helpers.push_str(&assertion);
                    cpp_helpers.push_str(&assertion);
                }
                rs.push_str("}\n");
                rust_helpers.push_str(&rs);
                c_helpers.push_str("}\n");
                cpp_helpers.push_str("}\n");
                helper
            });
            writeln!(rust, "{helper}(result,&y,id);").unwrap();
            writeln!(c, "{helper}(result,y,id);").unwrap();
            writeln!(cpp, "{helper}(result,y,id);").unwrap();
            rust.push_str("}}\n");
            c.push_str("}}\n");
            cpp.push_str("}}\n");
        }
        rust.push_str(&rust_helpers);
        rust.push_str("}\n");
        c.push_str("return 0;}\n");
        cpp.push_str("return 0;}\n");
        files.rust.push(file(format!("{slug}.rs"), "", rust));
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
    files
}
