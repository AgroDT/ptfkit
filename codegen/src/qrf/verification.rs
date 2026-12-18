//! Native verification callbacks share one model across each function's YAML cases.

use std::fmt::Write as _;

use convert_case::{Case, Casing as _};

use crate::{
    model::{CompiledFunction, QrfSelection},
    neural::public::{Files, file},
    render::Writer,
    targets::{Tolerances, c_result_name, native},
};

pub(crate) fn render(
    functions: &[CompiledFunction],
    tolerances: &Tolerances,
) -> anyhow::Result<Files> {
    let functions = functions
        .iter()
        .filter(|f| super::enabled(&f.entry.spec.functions[f.function_index]));
    let mut files = Files::default();
    for (slug, functions) in crate::targets::group_by_source(functions) {
        let includes = "#include \"support/qrf.h\"\n#include \"support/verification_cases.h\"\n#include \"support/tolerances.h\"\n";
        let mut c = format!("#include <ptfkit/{slug}.h>\n{includes}");
        let mut cpp = format!("{includes}import ptfkit.{slug};\n");
        let mut c_main = format!(
            "int main(int argc, char **argv) {{\nptfkit_test_cases_start(argc, argv);\n\
             const char *directory = ptfkit_qrf_test_directory({slug:?});\n\
             if (!directory) {{\nreturn 77;\n}}\n"
        );
        let mut cpp_main = c_main.clone();
        let entry = &functions[0].entry;
        for resolved in functions {
            let function = &entry.spec.functions[resolved.function_index];
            let name = &function.name;
            let file = function.verification_cases_file.as_deref().unwrap();
            let binding = super::computation::model(entry, resolved.function_index)?;
            let model = &binding.name;
            let result = c_result_name(function.result_class().unwrap());
            let mut c_body = Writer::new();
            let mut cpp_body = Writer::new();
            let selected = format!("\nif (ptfkit_test_function_selected({name:?})) {{\n");
            c_main.push_str(&selected);
            cpp_main.push_str(&selected);
            if let Some(selection) = &entry.spec.qrf_selection {
                let api = selection.api_name.as_deref().unwrap_or(slug);
                let class = api.to_case(Case::Pascal);
                let target = binding.target.as_deref().unwrap();
                let (method, ty) = super::target_names(target);
                let variant = super::variant_name(target, model);
                let choice = format!("PTFKIT_{api}_{method}_{variant}").to_ascii_uppercase();
                let prepared = format!("ptfkit_{api}_{method}_prepared");
                writeln!(
                    c_main,
                    "ptfkit_{api} *collection;\n\
                     if (ptfkit_{api}_from_dir(directory, &collection) != PTFKIT_MODEL_OK) {{\nreturn 1;\n}}\n\n\
                     PTFKIT_TEST_CASES({file:?}, {name}, collection);\n\
                     ptfkit_{api}_free(collection);\n}}"
                )?;
                writeln!(
                    cpp_main,
                    "auto collection = ptfkit::{class}::from_dir(directory);\n\
                     PTFKIT_TEST_CASES({file:?}, {name}, &collection);\n}}"
                )?;
                native::external_callback(&mut c_body, resolved, tolerances, |writer| {
                    writer.line(format_args!(
                        "ptfkit_{api} *collection = (ptfkit_{api} *)sample.context;"
                    ));
                    writer.line(format_args!("ptfkit_{api}_inputs soil = {{0}};"));
                    write_inputs(writer, resolved, selection, false);
                    writer.blank_line();
                    writer.line(format_args!("{prepared} *prepared;"));
                    writer.line("ptfkit_qrf_error error;");
                    writer.line(format_args!("if (ptfkit_{api}_prepare_{method}(collection, {choice}, &soil, &prepared, &error) != PTFKIT_MODEL_OK) {{"));
                    writer.indented(|writer| {
                        writer.line(r#"fprintf(stderr, "%s: %s\n", sample.id, error.message);"#);
                        writer.line("return 0;");
                    });
                    writer.line("}");
                    writer.blank_line();
                    writer.line(format_args!("{result} result;"));
                    writer.line(format_args!(
                        "ptfkit_model_status status = {prepared}_calc(prepared, &result);"
                    ));
                    writer.line(format_args!("{prepared}_free(prepared);"));
                    writer.line("if (status != PTFKIT_MODEL_OK) {");
                    writer.indented(|writer| writer.line("return 0;"));
                    writer.line("}");
                });
                native::external_callback(&mut cpp_body, resolved, tolerances, |writer| {
                    writer.line(format_args!(
                        "auto &collection = *static_cast<ptfkit::{class} *>(sample.context);"
                    ));
                    writer.line(format_args!("ptfkit::{class}Inputs soil{{}};"));
                    write_inputs(writer, resolved, selection, true);
                    writer.blank_line();
                    writer.line(format_args!("const auto result = collection.prepare_{method}(ptfkit::{class}::{ty}::{variant}, soil).calc();"));
                });
            } else {
                let arguments = function
                    .inputs
                    .iter()
                    .map(|input| format!("ptfkit_test_case_input(sample, {:?})", input.name()))
                    .collect::<Vec<_>>()
                    .join(", ");
                writeln!(
                    c_main,
                    "ptfkit_qrf_model *model;\n\
                     if (ptfkit_qrf_from_dir(directory, {slug:?}, {model:?}, &model) != PTFKIT_MODEL_OK) {{\nreturn 1;\n}}\n\n\
                     PTFKIT_TEST_CASES({file:?}, {name}, model);\n\
                     ptfkit_qrf_free(model);\n}}"
                )?;
                writeln!(
                    cpp_main,
                    "auto model = ptfkit::{slug}_qrf::Model::from_dir(directory, {model:?});\n\
                     PTFKIT_TEST_CASES({file:?}, {name}, &model);\n}}"
                )?;
                native::external_callback(&mut c_body, resolved, tolerances, |writer| {
                    writer.line(
                        "const ptfkit_qrf_model *model = (const ptfkit_qrf_model *)sample.context;",
                    );
                    writer.line(format_args!("{result} result;"));
                    writer.line(format_args!(
                        "if ({name}(model, {arguments}, &result) != PTFKIT_MODEL_OK) {{"
                    ));
                    writer.indented(|writer| writer.line("return 0;"));
                    writer.line("}");
                });
                native::external_callback(&mut cpp_body, resolved, tolerances, |writer| {
                    writer.line(format_args!("const auto &model = *static_cast<const ptfkit::{slug}_qrf::Model *>(sample.context);"));
                    writer.line(format_args!(
                        "const auto result = model.{name}({arguments});"
                    ));
                });
            }
            writeln!(c, "\n{}", c_body.into_string().trim_end())?;
            writeln!(cpp, "\n{}", cpp_body.into_string().trim_end())?;
        }
        let finish = "\nreturn ptfkit_test_cases_finish();\n}\n";
        files.c_tests.push(file(
            format!("qrf_{slug}.c"),
            super::C_HEADER,
            c + "\n" + &c_main + finish,
        ));
        files.cpp_tests.push(file(
            format!("qrf_{slug}.cpp"),
            super::C_HEADER,
            cpp + "\n" + &cpp_main + finish,
        ));
    }
    Ok(files)
}

fn write_inputs(
    writer: &mut Writer,
    resolved: &CompiledFunction,
    selection: &QrfSelection,
    cpp: bool,
) {
    for input in &resolved.entry.spec.functions[resolved.function_index].inputs {
        let name = input.name();
        let optional = !cpp
            && !selection
                .required_predictors
                .iter()
                .any(|field| field == name);
        let suffix = if optional {
            writer.line(format_args!("soil.{name}.present = true;"));
            ".value"
        } else {
            ""
        };
        writer.line(format_args!(
            "soil.{name}{suffix} = ptfkit_test_case_input(sample, {name:?});"
        ));
    }
}
