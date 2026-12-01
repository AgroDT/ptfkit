//! Specification verification through the public external-model APIs.
use crate::{
    model::{CompiledFunction, CompiledInput, ToleranceSource},
    neural::public::{Files, file},
};
use std::fmt::Write as _;

pub(crate) fn render(functions: &[CompiledFunction]) -> Files {
    let functions = functions
        .iter()
        .filter(|f| super::enabled(&f.entry.spec.functions[f.function_index]))
        .cloned()
        .collect::<Vec<_>>();
    let mut files = Files::default();
    for (slug, functions) in crate::targets::group_by_source(&functions) {
        let mut rust = String::from("\n#[cfg(test)]\nmod qrf_verification {\n");
        let mut c = format!(
            "#include <ptfkit/{slug}.h>\n#include \"support/close_enough.h\"\n#include \"support/qrf_models.h\"\nint main(void) {{const char *directory=qrf_test_directory();if(!directory)return 77;\n"
        );
        let mut cpp = format!(
            "#include \"support/close_enough.h\"\n#include \"support/qrf_models.h\"\nimport ptfkit.{slug};\nint main(){{const char *directory=qrf_test_directory();if(!directory)return 77;\n"
        );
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
            let filename = format!("{model}.ptfq");
            for case in &resolved.verification_cases {
                let inputs = case
                    .inputs
                    .iter()
                    .map(|value| match value {
                        CompiledInput::Number(value) => format!("{value:?}"),
                        _ => unreachable!("QRF predictors are numeric"),
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                writeln!(rust,"#[test]\n#[ignore = \"requires PTFKIT_QRF_MODELS; run mise run qrf:verify <models>\"]\nfn {name}_{}(){{let directory=std::env::var_os(\"PTFKIT_QRF_MODELS\").expect(\"PTFKIT_QRF_MODELS must name the imported model directory\");let model=crate::models::Euptf2Model::load({model:?},std::path::PathBuf::from(directory).join({filename:?})).expect(\"load authenticated verification model\");let result=model.{name}({inputs}).unwrap();",case.id).unwrap();
                writeln!(c,"{{char *path=qrf_test_path(directory,{model:?});ptfkit_euptf2_model *model=NULL;ptfkit_model_status status=ptfkit_euptf2_load({model:?},path,&model);free(path);if(status!=PTFKIT_MODEL_OK){{fprintf(stderr,\"cannot load {model}: status %d\\n\",(int)status);return 1;}}{ct} result;status={name}(model,{inputs},&result);if(status!=PTFKIT_MODEL_OK){{fprintf(stderr,\"{name}: status %d\\n\",(int)status);ptfkit_euptf2_free(model);return 1;}}").unwrap();
                writeln!(cpp,"{{char *path=qrf_test_path(directory,{model:?});auto model=ptfkit::Euptf2Model::load({model:?},path);free(path);const auto result=model.{name}({inputs});").unwrap();
                for ((field, expected), tolerance) in function
                    .outputs
                    .fields()
                    .iter()
                    .zip(&case.expected)
                    .zip(&resolved.output_tolerances)
                {
                    let source = match &tolerance.source {
                        ToleranceSource::Registry => "registry".to_owned(),
                        ToleranceSource::SourceOverride(location) => {
                            format!("source override: {location}")
                        }
                    };
                    let args = format!(
                        "result.{}, {expected:?}, {:?}, {:?}, {:?}, {:?}, {source:?}",
                        field.name,
                        tolerance.absolute,
                        tolerance.relative,
                        tolerance.quantity,
                        tolerance.unit
                    );
                    writeln!(rust, "crate::test_support::assert_close({args});").unwrap();
                    let case_id = format!("{name}/{}", case.id);
                    let assertion = format!("assert_close({args}, {case_id:?});\n");
                    c.push_str(&assertion);
                    cpp.push_str(&assertion);
                }
                rust.push_str("}\n");
                c.push_str("ptfkit_euptf2_free(model);}\n");
                cpp.push_str("}\n");
            }
        }
        rust.push_str("}\n");
        c.push_str("return 0;}\n");
        cpp.push_str("return 0;}\n");
        files.rust.push(file(format!("{slug}.rs"), "", rust));
        files.c_tests.push(file(
            format!("qrf_{slug}.c"),
            "/* @generated by ptfkit-codegen; DO NOT EDIT. */\n",
            c,
        ));
        files.cpp_tests.push(file(
            format!("qrf_{slug}.cpp"),
            "/* @generated by ptfkit-codegen; DO NOT EDIT. */\n",
            cpp,
        ));
    }
    files
}
