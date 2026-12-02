//! Specification verification through the public model APIs.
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
            "#include <ptfkit/{slug}.h>\n#include \"support/close_enough.h\"\nint main(void) {{\n"
        );
        let mut cpp =
            format!("#include \"support/close_enough.h\"\nimport ptfkit.{slug};\nint main(){{\n");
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
            writeln!(rust,"#[test] fn {name}(){{let model=crate::models::Euptf2Model::builtin({model:?}).unwrap();for (x,y) in [").unwrap();
            let table = format!(
                "{{static const struct{{double x[{ni}],y[{no}];}}cases[]={{\n// clang-format off\n"
            );
            c.push_str(&table);
            cpp.push_str(&table);
            for case in &resolved.verification_cases {
                let x = case
                    .inputs
                    .iter()
                    .map(|value| match value {
                        CompiledInput::Number(n) => format!("{n:?}"),
                        _ => unreachable!(),
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                let y = case
                    .expected
                    .iter()
                    .map(|v| format!("{v:?}"))
                    .collect::<Vec<_>>()
                    .join(",");
                writeln!(rust, "([{x}],[{y}]),").unwrap();
                let row = format!("            {{{{{x}}}, {{{y}}}}},\n");
                c.push_str(&row);
                cpp.push_str(&row);
            }
            writeln!(rust, "]{{let result=model.{name}({args}).unwrap();").unwrap();
            writeln!(c,"// clang-format on\n}};const ptfkit_euptf2_model *model=ptfkit_euptf2_builtin({model:?});for(size_t i=0;i<sizeof(cases)/sizeof(cases[0]);i++){{const double *x=cases[i].x,*y=cases[i].y;{ct} result;if({name}(model,{args},&result)!=PTFKIT_MODEL_OK)return 1;").unwrap();
            writeln!(cpp,"// clang-format on\n}};const auto model=ptfkit::Euptf2Model::builtin({model:?});for(const auto &row:cases){{const auto &x=row.x;const auto &y=row.y;const auto result=model.{name}({args});").unwrap();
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
                writeln!(rust, "crate::test_support::assert_close({args});").unwrap();
                let case_id = name;
                let assertion = format!("assert_close({args}, {case_id:?});\n");
                c.push_str(&assertion);
                cpp.push_str(&assertion);
            }
            rust.push_str("}}\n");
            c.push_str("}}\n");
            cpp.push_str("}}\n");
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
