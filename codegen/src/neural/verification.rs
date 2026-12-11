//! Verification cases exercise explicitly initialized public calculation methods.

use super::public::Files;
use crate::{
    model::{CompiledInput, Entry},
    output::GeneratedFile,
};
use std::fmt::Write as _;

pub(super) fn render(
    entry: &Entry,
    class: &str,
    prefix: &str,
    test_stem: &str,
    files: &mut Files,
) -> anyhow::Result<String> {
    let slug = &entry.slug;
    let mut rust = String::from(
        "\n#[cfg(test)] mod tests {use super::*;use crate::test_support::compare::resolved_tolerance;\n\n#[test]fn bundled_instances_share_weights(){let a=bundled::builtin();let b=bundled::builtin();assert!(std::ptr::eq(a.data,b.data));}\n",
    );
    let mut c = format!(
        "#include <ptfkit/{slug}.h>\n#include \"support/close_enough.h\"\nint main(void){{ptfkit_model *model=NULL;if(ptfkit_{prefix}_builtin(&model)!=PTFKIT_MODEL_OK)return 1;ptfkit_model *other=NULL;if(ptfkit_{prefix}_builtin(&other)!=PTFKIT_MODEL_OK)return 2;if(model->detail_data!=other->detail_data||model->detail_networks!=other->detail_networks)return 3;ptfkit_{prefix}_free(other);\n"
    );
    let mut cpp = format!(
        "#include \"support/close_enough.h\"\nimport ptfkit.{slug};\nint main(){{auto model=ptfkit::{class}::builtin();\n"
    );
    let functions = crate::compile::functions(vec![entry.clone()])?;
    for function in &functions {
        let spec = &entry.spec.functions[function.function_index];
        if !super::public::enabled(spec) || function.verification_cases.is_empty() {
            continue;
        }
        let name = &function.core.name;
        let inputs = &function.core.inputs;
        let fields = spec.outputs.fields();
        let ni = inputs.len();
        let no = fields.len();
        let native_table = |mode_type| {
            format!(
                "{{const struct {{const char *id; {mode_type} mode; double inputs[{ni}],expected[{no}];}} cases[]={{\n"
            )
        };
        c.push_str(&native_table("ptfkit_estimate"));
        cpp.push_str(&native_table("ptfkit::Estimate"));
        rust.push_str("\n#[rstest::rstest]\n");
        for case in &function.verification_cases {
            let mode = case.estimate.unwrap_or_default().variant();
            let upper = mode.to_uppercase();
            let values = case
                .inputs
                .iter()
                .map(|input| match input {
                    CompiledInput::Number(v) => format!("{v:?}"),
                    _ => unreachable!("dense inputs are numeric"),
                })
                .collect::<Vec<_>>()
                .join(",");
            let expected = case
                .expected
                .iter()
                .map(|v| format!("{v:?}"))
                .collect::<Vec<_>>()
                .join(",");
            let id = &case.id;
            let label = crate::targets::rust::verification_case_label(id);
            writeln!(
                rust,
                "#[case::{label}(Estimate::{mode},[{values}],[{expected}])]"
            )?;
            writeln!(
                c,
                "{{{id:?},PTFKIT_ESTIMATE_{upper},{{{values}}},{{{expected}}}}},"
            )?;
            writeln!(
                cpp,
                "{{{id:?},ptfkit::Estimate::{mode},{{{values}}},{{{expected}}}}},"
            )?;
        }
        let args = |array: &str| {
            (0..ni)
                .map(|i| format!("{array}[{i}]"))
                .collect::<Vec<_>>()
                .join(",")
        };
        writeln!(
            rust,
            "fn {name}_verification_cases(#[case] mode: Estimate, #[case] inputs: [f64; {ni}], #[case] expected: [f64; {no}]) {{\n\
             let model = {class}::builtin().unwrap();\n\
             let result = model.{name}({}, mode).unwrap();",
            args("inputs")
        )?;
        writeln!(
            c,
            "}};for(size_t i=0;i<sizeof(cases)/sizeof(cases[0]);++i){{ptfkit_{prefix}_statistics result;if({name}_estimate(model,{},cases[i].mode,&result)!=PTFKIT_MODEL_OK)return 4;",
            args("cases[i].inputs")
        )?;
        writeln!(
            cpp,
            "}};for(const auto &sample:cases){{auto result=model.{name}({},sample.mode);",
            args("sample.inputs")
        )?;
        for (i, (field, tolerance)) in fields.iter().zip(&function.output_tolerances).enumerate() {
            let absolute = tolerance.absolute;
            let relative = tolerance.relative;
            let quantity = &tolerance.quantity;
            let unit = &tolerance.unit;
            let source = match &tolerance.source {
                crate::model::ToleranceSource::Registry => "registry".to_owned(),
                crate::model::ToleranceSource::SourceOverride(s) => format!("source override: {s}"),
            };
            let f = &field.name;
            let tolerances = format!("{absolute:?},{relative:?},{quantity:?},{unit:?},{source:?}");
            writeln!(
                rust,
                "assertables::assert_in_delta!(result.{f}, expected[{i}], resolved_tolerance(expected[{i}], {absolute:?}, {relative:?}));"
            )?;
            writeln!(
                c,
                "assert_close(result.{f},cases[i].expected[{i}],{tolerances},cases[i].id);"
            )?;
            writeln!(
                cpp,
                "assert_close(result.{f},sample.expected[{i}],{tolerances},sample.id);"
            )?;
        }
        rust.push_str("}\n");
        for text in [&mut c, &mut cpp] {
            text.push_str("}}\n");
        }
    }
    rust.push_str("}\n");
    writeln!(c, "ptfkit_{prefix}_free(model);return 0;}}")?;
    cpp.push_str("return 0;}\n");
    files.c_tests.push(GeneratedFile::new(
        format!("{test_stem}.c").into(),
        format!("/* @generated by ptfkit-codegen; DO NOT EDIT. */\n{c}"),
    ));
    files.cpp_tests.push(GeneratedFile::new(
        format!("{test_stem}.cpp").into(),
        format!("/* @generated by ptfkit-codegen; DO NOT EDIT. */\n{cpp}"),
    ));
    Ok(rust)
}
