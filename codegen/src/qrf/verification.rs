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
            let ct = crate::targets::c_result_name(ty);
            let ni = function.inputs.len();
            let no = function.outputs.fields().len();
            let args = (0..ni)
                .map(|i| format!("x[{i}]"))
                .collect::<Vec<_>>()
                .join(",");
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
                writeln!(rust,"#[test] fn {name}(){{let Some(directory)=crate::test_support::qrf_weights_dir({slug:?}) else{{return;}};let collection=super::QrfCollection::from_dir(directory);for (id,x,y) in include!(\"model_cases/{name}.rs\"){{let soil=super::QrfInputs::new({required}){optional};let result=collection.prepare_{method}(super::{ty}::{variant},&soil).unwrap().calc().unwrap();").unwrap();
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
                let mut rs=format!("fn {helper}(result: super::{ty},y:&[f64;{no}],id:&str){{\n");
                writeln!(c_helpers,"static void {helper}({ct} result,const double *y,const char *id){{").unwrap();
                writeln!(cpp_helpers,"static void {helper}(const ptfkit::{ty} &result,const double *y,const char *id){{").unwrap();
                for args in &fields {
                    writeln!(rs,"crate::test_support::assert_case_close({args},id);").unwrap();
                    let assertion=format!("assert_close({args},id);\n");
                    c_helpers.push_str(&assertion);
                    cpp_helpers.push_str(&assertion);
                }
                rs.push_str("}\n\n");
                rust_helpers.push_str(&rs);
                c_helpers.push_str("}\n\n");
                cpp_helpers.push_str("}\n\n");
                helper
            });
            writeln!(rust, "{helper}(result,&y,id);").unwrap();
            writeln!(c, "{helper}(result,y,id);").unwrap();
            writeln!(cpp, "{helper}(result,y,id);").unwrap();
            rust.push_str("}}\n\n");
            if api.is_some() {
                c.push_str("}}\n\n");
            } else {
                c.push_str("}\n\nptfkit_qrf_free(model);\n}\n\n");
            }
            cpp.push_str("}}\n\n");
        }
        rust.push_str(&rust_helpers);
        rust.push_str("}\n");
        if let Some(api) = api {
            writeln!(c, "ptfkit_{api}_free(collection);").unwrap();
        }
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
