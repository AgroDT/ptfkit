use std::{collections::BTreeSet, path::PathBuf};

use crate::targets::Result;

use crate::render::markdown::HEADER;
use crate::{
    documentation::{self as docs},
    model::{CompiledFunction, EnumDefinition, Output, OutputField},
    output::GeneratedFile,
    render::{Writer, markdown},
    targets::{
        group_by_source,
        native::{c_enum_member, c_enum_module, c_enum_name, c_result_name},
    },
};

#[cfg(test)]
pub(crate) fn render(functions: &[CompiledFunction]) -> Result<Vec<GeneratedFile>> {
    let metadata = crate::targets::formula_metadata(functions);
    let mut files = shared(
        &metadata.iter().collect::<Vec<_>>(),
        &crate::targets::shared_enum_groups(functions),
    )?;
    files.extend(local(functions)?);
    Ok(files)
}

pub(in crate::targets) fn local(functions: &[CompiledFunction]) -> Result<Vec<GeneratedFile>> {
    let mut files = Vec::new();
    for (slug, functions) in group_by_source(functions) {
        files.push(header_file(format!("headers/{slug}.md"), slug, |writer| {
            render_header(writer, slug, &functions)
        })?);
    }
    Ok(files)
}

pub(in crate::targets) fn shared(
    sources: &[&crate::targets::Source],
    shared: &crate::targets::Shared<'_>,
) -> Result<Vec<GeneratedFile>> {
    let mut files = vec![markdown::markdown_file("index.md", |writer| {
        render_index(writer, sources, shared);
    })];
    files.push(header_file("headers/ptfkit.md", "ptfkit", |writer| {
        render_umbrella(writer, sources, shared);
        Ok(())
    })?);
    for (module, definitions) in shared {
        files.push(header_file(
            format!("headers/{module}.md"),
            module,
            |writer| {
                writer.write(HEADER);
                writer.write(format_args!("# `<ptfkit/{module}.h>`\n\n"));
                markdown::code_block(writer, "c", |writer| {
                    writer.line(format_args!("#include <ptfkit/{module}.h>"));
                });
                for definition in definitions {
                    render_enum(writer, &format!("ptfkit_{module}"), definition, true);
                }
                Ok(())
            },
        )?);
    }

    let mut index_entries = sources
        .iter()
        .flat_map(|source| {
            source
                .formulas
                .iter()
                .map(move |(name, summary)| (&source.slug, name, summary))
        })
        .collect::<Vec<_>>();
    index_entries.sort_by_key(|(_, name, _)| natural_sort_key(name));
    files.push(markdown::markdown_file("functions.md", |writer| {
        render_functions_index(writer, &index_entries);
    }));
    Ok(files)
}

fn header_file(
    path: impl Into<PathBuf>,
    slug: &str,
    render: impl FnOnce(&mut Writer) -> Result<()>,
) -> Result<GeneratedFile> {
    let mut writer = Writer::new();
    markdown::frontmatter(&mut writer, |writer| {
        writer.line(format_args!("title: \"{slug}.h\""));
    });
    render(&mut writer)?;
    Ok(GeneratedFile::new(
        path.into(),
        markdown::markdown_contents(writer),
    ))
}

fn render_index(
    writer: &mut Writer,
    sources: &[&crate::targets::Source],
    shared: &std::collections::BTreeMap<&str, Vec<&EnumDefinition>>,
) {
    markdown::generated_frontmatter(writer, |writer| {
        writer.line("title: C API reference");
    });
    writer.write("# C API reference\n\nptfkit's C API is organized around installed headers.\n\n## Umbrella header\n\n- [`<ptfkit/ptfkit.h>`](headers/ptfkit.md) — Aggregates all public ptfkit headers.\n\n");
    if !shared.is_empty() {
        writer.write("## Shared domain headers\n\n");
        for module in shared.keys() {
            writer.line(format_args!(
                "- [`<ptfkit/{module}.h>`](headers/{module}.md)"
            ));
        }
        writer.blank_line();
    }
    writer.write("## Source headers\n\n");
    for source in sources {
        let slug = &source.slug;
        let summary = &source.summary;
        writer.line(format_args!(
            "- [`<ptfkit/{slug}.h>`](headers/{slug}.md) — {}",
            escape_text(summary)
        ));
    }
    writer.blank_line();
    writer.line("See the [function index](functions.md) for all public C functions.");
}

fn render_umbrella(
    writer: &mut Writer,
    sources: &[&crate::targets::Source],
    shared: &std::collections::BTreeMap<&str, Vec<&EnumDefinition>>,
) {
    writer.write(HEADER);
    writer.write("# `<ptfkit/ptfkit.h>`\n\n");
    markdown::code_block(writer, "c", |writer| {
        writer.line("#include <ptfkit/ptfkit.h>");
    });
    writer.write(
        "This umbrella header aggregates every public ptfkit header. Include an individual header when only one module is needed.\n\n## Included headers\n\n",
    );
    for module in shared.keys() {
        writer.line(format_args!("- [`<ptfkit/{module}.h>`]({module}.md)"));
    }
    for source in sources {
        let slug = &source.slug;
        writer.line(format_args!(
            "- [`<ptfkit/{slug}.h>`]({slug}.md) — {}",
            escape_text(&source.summary,)
        ));
    }
}

fn render_header(writer: &mut Writer, slug: &str, functions: &[&CompiledFunction]) -> Result<()> {
    let first = functions
        .first()
        .expect("compiled source contains at least one function");
    let source = docs::for_source(&first.entry.spec.source, &first.entry.spec.scope);
    writer.write(HEADER);
    writer.write(format_args!("# `<ptfkit/{slug}.h>`\n\n"));
    markdown::code_block(writer, "c", |writer| {
        writer.line(format_args!("#include <ptfkit/{slug}.h>"));
    });
    writer.write(format_args!(
        "{}\n\n## Source\n\n{}\n\n",
        escape_text(source.summary),
        escape_text(source.reference.citation),
    ));
    if let Some(doi) = source.reference.doi {
        writer.write(format_args!(
            "[DOI: {}]({})\n\n",
            escape_text(doi.identifier),
            doi.url
        ));
    }
    if source.territory.is_some() || source.dataset.is_some() {
        writer.write("## Scope\n\n");
        if let Some(territory) = source.territory {
            writer.write(format_args!(
                "**Territory:** {}\n\n",
                escape_text(territory)
            ));
        }
        if let Some(dataset) = source.dataset {
            writer.write(format_args!("**Dataset:** {}\n\n", escape_text(dataset)));
        }
    }
    writer.write(format_args!(
        "[PTF catalog page](../../../ptf-catalog/sources/{slug}.md)\n\n"
    ));

    let shared = functions
        .iter()
        .flat_map(|function| &spec(function).inputs)
        .filter_map(|input| {
            let definition = input.enum_type()?;
            Some((
                definition.shared_document()?,
                definition.enum_type.name.as_str(),
            ))
        })
        .collect::<BTreeSet<_>>();
    if !shared.is_empty() {
        writer.write("## Shared types\n\n");
        for (module, name) in shared {
            let type_name = c_enum_name(&format!("ptfkit_{module}"), name);
            writer.line(format_args!("- [`{type_name}`]({module}.md#{type_name})"));
        }
        writer.blank_line();
    }

    let mut enums = BTreeSet::new();
    for function in functions {
        for input in &spec(function).inputs {
            if let Some(definition) = input
                .enum_type()
                .filter(|definition| !definition.is_shared())
                && enums.insert(definition.identity().to_owned())
            {
                render_enum(
                    writer,
                    &c_enum_module(&definition.enum_type, slug),
                    definition,
                    true,
                );
            }
        }
    }
    let mut structures = BTreeSet::new();
    for function in functions {
        if let Output::Struct(_) = &function.core.output {
            let spec = spec(function);
            let name = spec
                .result_class()
                .expect("record output has a result class");
            let c_name = c_result_name(name);
            if structures.insert(c_name.clone()) {
                render_structure(writer, &c_name, spec.outputs.fields());
            }
        }
    }
    writer.write("## Functions\n\n");
    for function in functions {
        render_function_documentation(writer, function)?;
    }
    let entry = &functions[0].entry;
    if crate::neural::public::has_model(entry) {
        writer.blank_line();
        writer.line(format_args!(
            "## {}\n",
            crate::neural::public::model_class(entry)
        ));
        writer.write(crate::neural::public::documentation(entry, "###"));
    }
    Ok(())
}

fn render_enum(writer: &mut Writer, module: &str, definition: &EnumDefinition, c: bool) {
    let name = if c {
        c_enum_name(module, &definition.enum_type.name)
    } else {
        definition.enum_type.name.clone()
    };
    writer.write(format_args!("## `{name}`\n\n"));
    writer.write(format_args!("{}\n\n", escape_text(&definition.description)));
    markdown::code_block(writer, if c { "c" } else { "cpp" }, |writer| {
        writer.line(if c { "typedef enum {" } else { "enum class {" });
        writer.indented(|writer| {
            for member in &definition.values {
                let member_name = if c {
                    c_enum_member(module, &definition.enum_type.name, &member.name)
                } else {
                    member.name.clone()
                };
                writer.line(format_args!("{member_name},"));
            }
        });
        if c {
            writer.line(format_args!("}} {name};"));
        } else {
            writer.line("};");
        }
    });
    writer.line("| Member | Canonical value | Description |");
    writer.line("| --- | --- | --- |");
    for member in &definition.values {
        let member_name = if c {
            c_enum_member(module, &definition.enum_type.name, &member.name)
        } else {
            member.name.clone()
        };
        writer.line(format_args!(
            "| `{member_name}` | `{}` | {} |",
            escape_table(&member.value),
            member
                .description
                .as_deref()
                .map(escape_table)
                .unwrap_or_default()
        ));
    }
    writer.blank_line();
}

fn render_structure(writer: &mut Writer, name: &str, fields: &[OutputField]) {
    writer.write(format_args!("## `{name}`\n\n"));
    markdown::code_block(writer, "c", |writer| {
        writer.line("typedef struct {");
        writer.indented(|writer| {
            for field in fields {
                writer.line(format_args!("double {};", field.name));
            }
        });
        writer.line(format_args!(" }} {name};"));
    });
    writer.line("| Field | Description |");
    writer.line("| --- | --- |");
    for field in fields {
        writer.line(format_args!(
            "| `{}` | {} |",
            field.name,
            parameter_details(field)
        ));
    }
    writer.blank_line();
}

fn render_function_documentation(writer: &mut Writer, function: &CompiledFunction) -> Result<()> {
    let spec = spec(function);
    let document = docs::for_function(spec);
    let anchor = function_anchor(&function.core.name);
    writer.write(format_args!(
        "### `{}` {{#{anchor}}}\n\n{}\n\n",
        function.core.name,
        escape_text(document.summary),
    ));
    let signature = signature(function)?;
    markdown::code_block(writer, "c", |writer| {
        writer.line(format_args!("{signature};"));
    });
    writer.write("#### Parameters\n\n| Name | Direction | Description |\n| --- | --- | --- |\n");
    for parameter in document.parameters {
        writer.line(format_args!(
            "| `{}` | in | {} |",
            parameter.name(),
            parameter_details(parameter)
        ));
    }
    writer.blank_line();
    writer.write("#### Returns\n\n");
    match document.returns {
        docs::Returns::Scalar(field) => {
            writer.write(format_args!("{}\n\n", parameter_details(field)));
        }
        docs::Returns::Record { .. } => {
            let name = spec
                .result_class()
                .expect("record output has a result class");
            writer.write(format_args!("A `{}` value.\n\n", c_result_name(name)));
        }
    }
    for note in document.notes {
        render_admonition(writer, "note", note);
    }
    for warning in document.warnings {
        render_admonition(writer, "warning", warning);
    }
    Ok(())
}

fn render_functions_index(writer: &mut Writer, functions: &[(&String, &String, &String)]) {
    markdown::generated_frontmatter(writer, |writer| {
        writer.line("title: C function index");
    });
    writer.write("# C function index\n\n| Function | Summary | Header |\n| --- | --- | --- |\n");
    for (slug, name, summary) in functions {
        writer.line(format_args!(
            "| [`{0}`](headers/{1}.md#{2}) | {3} | [`<ptfkit/{1}.h>`](headers/{1}.md) |",
            name,
            slug,
            function_anchor(name),
            escape_table(summary),
        ));
    }
}

fn signature(function: &CompiledFunction) -> Result<String> {
    let spec = spec(function);
    let result = match &function.core.output {
        Output::Scalar => "double".to_owned(),
        Output::Struct(_) => c_result_name(
            spec.result_class()
                .expect("record output has a result class"),
        ),
    };
    Ok(format!(
        "static inline {result} {}({})",
        function.core.name,
        spec.inputs
            .iter()
            .map(|input| match input.enum_type() {
                Some(definition) => format!(
                    "{} {}",
                    c_enum_name(
                        &c_enum_module(&definition.enum_type, &function.entry.slug),
                        &definition.enum_type.name
                    ),
                    input.name()
                ),
                None => format!("double {}", input.name()),
            })
            .collect::<Vec<_>>()
            .join(", ")
    ))
}

fn spec(function: &CompiledFunction) -> &crate::model::Function {
    &function.entry.spec.functions[function.function_index]
}

fn function_anchor(name: &str) -> String {
    format!("function-{name}")
}

fn parameter_details(parameter: &impl docs::ParameterMetadata) -> String {
    escape_table(&docs::parameter_details(parameter))
}

fn render_admonition(writer: &mut Writer, kind: &str, body: &str) {
    markdown::admonition(writer, kind, body, escape_text);
}

fn escape_text(value: &str) -> String {
    value.replace('\\', "\\\\").replace('`', "\\`")
}

fn escape_table(value: &str) -> String {
    escape_text(value).replace('\n', " ").replace('|', "\\|")
}

fn natural_sort_key(value: &str) -> String {
    crate::targets::python::natural_sort_key(value)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use snapbox::IntoData;

    use super::*;

    fn rendered_files() -> Vec<GeneratedFile> {
        let mut entries = crate::test_support::entries();
        entries.reverse();
        let compiled = crate::compile::functions(entries).expect("test specifications compile");
        render(&compiled).expect("C documentation renders")
    }

    fn contents<'a>(files: &'a [GeneratedFile], path: &str) -> &'a str {
        &files
            .iter()
            .find(|file| file.path == Path::new(path))
            .unwrap_or_else(|| panic!("missing generated file {path}"))
            .contents
    }

    #[test]
    fn shared_enum_is_documented_at_its_header_and_linked_from_consumers() {
        let root = crate::test_support::fixture_root("c-shared-reference");
        crate::test_support::copy_shared_definition_fixture(&root);
        let entries = crate::load_validated_specifications(&root).unwrap();
        let functions = crate::compile::functions(entries).unwrap();
        let files = render(&functions).unwrap();
        let shared = contents(&files, "headers/soil.md");
        assert!(shared.contains("## `ptfkit_soil_shared_category`"));
        assert!(shared.contains("Shared category."));
        let index = contents(&files, "index.md");
        assert!(index.contains("headers/soil.md"));
        assert!(index.find("## Umbrella header") < index.find("## Shared domain headers"));
        assert!(index.find("## Shared domain headers") < index.find("## Source headers"));
        for source in ["first2026", "second2026"] {
            let page = contents(&files, &format!("headers/{source}.md"));
            assert!(
                page.contains(
                    "[`ptfkit_soil_shared_category`](soil.md#ptfkit_soil_shared_category)"
                )
            );
            assert!(!page.contains("## `ptfkit_soil_shared_category`"));
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn documents_headers_functions_and_record_fields_from_compiled_sources() {
        let files = rendered_files();
        let index = contents(&files, "index.md");
        let page = contents(&files, "headers/example2000.md");
        let function_index = contents(&files, "functions.md");

        snapbox::assert_data_eq!(
            index,
            snapbox::file!["../../fixtures/expected/reference/c/index.md"]
        );
        snapbox::assert_data_eq!(
            page,
            snapbox::file!["../../fixtures/expected/reference/c/example2000.md"]
        );
        snapbox::assert_data_eq!(
            function_index,
            snapbox::file!["../../fixtures/expected/reference/c/functions.md"]
        );
    }

    #[test]
    fn umbrella_lists_each_source_header_once_in_slug_order() {
        let files = rendered_files();
        let umbrella = contents(&files, "headers/ptfkit.md");
        assert_eq!(
            umbrella
                .lines()
                .filter(|line| line.starts_with("- [`<ptfkit/"))
                .collect::<Vec<_>>(),
            [
                "- [`<ptfkit/example1999.h>`](example1999.md) — Synthetic rendering example1999.",
                "- [`<ptfkit/example2000.h>`](example2000.md) — Synthetic rendering example2000."
            ]
        );
    }

    #[test]
    fn escapes_markdown_sensitive_text() {
        assert_eq!(escape_text("a `name` \\ value"), "a \\`name\\` \\\\ value");
        assert_eq!(escape_table("a|b\nc"), "a\\|b c");
    }

    #[test]
    fn function_anchors_are_stable() {
        assert_eq!(
            function_anchor("calc_ptf_example2000"),
            "function-calc_ptf_example2000"
        );
    }

    #[test]
    fn natural_ordering_handles_numeric_suffixes() {
        assert!(natural_sort_key("calc_2") < natural_sort_key("calc_10"));
    }

    #[test]
    fn renders_notes_and_warnings_as_admonitions() {
        let mut writer = Writer::new();
        render_admonition(&mut writer, "note", "Keep `value` in range.");
        render_admonition(&mut writer, "warning", "Do not use | as a separator.");
        // Preserve literal Markdown escapes instead of normalizing them as path separators.
        snapbox::assert_data_eq!(
            &writer.into_string(),
            snapbox::str!["!!! note\n\n    Keep \\`value\\` in range.\n\n!!! warning\n\n    Do not use | as a separator.\n\n\n"].raw(),
        );
    }
}
