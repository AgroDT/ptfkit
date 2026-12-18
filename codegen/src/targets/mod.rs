//! Render concrete generated products from compiled specifications.

mod catalog;
pub(crate) mod native;
pub(crate) use native::c_result_name;
pub(crate) mod python;
mod qrf_mixed;
mod reference;
pub(crate) mod rust;
mod tolerances;
pub(crate) use tolerances::Tolerances;

use std::{collections::BTreeMap, path::Path};

mod error;
pub(crate) use error::GenerationError;
type Result<T> = std::result::Result<T, GenerationError>;

use crate::{
    compile,
    model::{CompiledFunction, Output as FunctionOutput},
    output::{self, Output},
    semantic::VariableValue,
    specs::LoadedSpecifications,
};

pub(super) fn record_types(
    functions: &[&CompiledFunction],
) -> Result<BTreeMap<String, Vec<String>>> {
    let mut records = BTreeMap::new();
    for function in functions {
        if let FunctionOutput::Struct(fields) = &function.core.output {
            let name = function.entry.spec.functions[function.function_index]
                .result_class()
                .expect("record output has a result class");
            insert_record_type(&mut records, name, fields)?;
        }
        for lookup in function.ir.variables.iter().filter_map(|variable| {
            if let VariableValue::RecordLookup(lookup) = &variable.value {
                Some(lookup)
            } else {
                None
            }
        }) {
            insert_record_type(&mut records, &lookup.output.name, &lookup.output.fields)?;
        }
        for tree in function.ir.variables.iter().filter_map(|variable| {
            if let VariableValue::Tree(tree) = &variable.value {
                Some(tree)
            } else {
                None
            }
        }) {
            if let crate::semantic::ValueType::Record(record) = &tree.definition.output {
                insert_record_type(&mut records, &record.name, &record.fields)?;
            }
        }
    }
    Ok(records)
}

fn insert_record_type(
    records: &mut BTreeMap<String, Vec<String>>,
    name: &str,
    fields: &[String],
) -> Result<()> {
    if let Some(previous) = records.get(name)
        && previous != fields
    {
        return Err(GenerationError::ConflictingRecordFields {
            name: name.to_owned(),
        });
    }
    records.insert(name.to_owned(), fields.to_vec());
    Ok(())
}

#[cfg(test)]
pub(crate) fn render_rust_for_test(
    functions: &[CompiledFunction],
) -> Result<Vec<output::GeneratedFile>> {
    rust::render(functions)
}

#[cfg(test)]
pub(crate) fn render_native_for_test(
    functions: &[CompiledFunction],
) -> Result<(Vec<output::GeneratedFile>, Vec<output::GeneratedFile>)> {
    let rendered = native::render(functions)?;
    Ok((rendered.c_headers, rendered.cpp_modules))
}

#[cfg(test)]
pub(crate) fn render_python_extension_for_test(
    functions: &[CompiledFunction],
) -> Result<Vec<output::GeneratedFile>> {
    Ok(python::render(functions)?.extension)
}

pub(super) fn group_by_source<'a>(
    functions: impl IntoIterator<Item = &'a CompiledFunction>,
) -> BTreeMap<&'a str, Vec<&'a CompiledFunction>> {
    let mut sources: BTreeMap<&str, Vec<&CompiledFunction>> = BTreeMap::new();
    for function in functions {
        sources
            .entry(function.entry.slug.as_str())
            .or_default()
            .push(function);
    }
    sources
}

pub(super) fn shared_enum_groups<'a>(
    functions: impl IntoIterator<Item = &'a CompiledFunction>,
) -> BTreeMap<&'a str, Vec<&'a crate::model::EnumDefinition>> {
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    let mut seen = std::collections::BTreeSet::new();
    for definition in functions.into_iter().flat_map(|function| {
        function.entry.spec.functions[function.function_index]
            .inputs
            .iter()
            .filter_map(|input| input.enum_type())
    }) {
        if let Some(module) = definition.shared_document()
            && seen.insert(definition.identity())
        {
            groups.entry(module).or_default().push(definition);
        }
    }
    groups
}

type Shared<'a> = BTreeMap<&'a str, Vec<&'a crate::model::EnumDefinition>>;

#[derive(Clone, Debug, redb_derive::Value)]
pub(crate) struct Source {
    pub(crate) slug: String,
    summary: String,
    territory: Option<String>,
    names: Vec<String>,
    formulas: Vec<(String, String)>,
    enums: Vec<(String, String)>,
    callbacks: Vec<(String, String, bool)>,
    policies: Vec<tolerances::Policy>,
    python: bool,
    dense: bool,
    pub(crate) qrf: bool,
}

fn formula(f: &CompiledFunction) -> bool {
    let spec = &f.entry.spec.functions[f.function_index];
    !crate::neural::public::enabled(spec) && !crate::qrf::enabled(spec)
}

fn public_python(entry: &crate::model::Entry, functions: &[CompiledFunction]) -> bool {
    functions.iter().any(|f| f.entry.slug == entry.slug)
        || entry
            .spec
            .functions
            .iter()
            .any(|f| crate::neural::public::enabled(f) || crate::qrf::enabled(f))
        || matches!(
            entry.spec.generation.public_python,
            crate::model::PythonGeneration::Manual
        )
}

impl Source {
    fn new(entry: &crate::model::Entry, functions: &[CompiledFunction]) -> Self {
        let local = || functions.iter().filter(|f| f.entry.slug == entry.slug);
        let formulas = local()
            .filter(|f| formula(f))
            .map(|f| {
                (
                    f.core.name.clone(),
                    f.entry.spec.functions[f.function_index]
                        .public_api
                        .summary
                        .clone(),
                )
            })
            .collect();
        let enums = shared_enum_groups(local().filter(|f| formula(f)))
            .into_iter()
            .flat_map(|(module, defs)| {
                defs.into_iter()
                    .map(move |d| (module.to_owned(), d.enum_type.name.clone()))
            })
            .collect();
        let callbacks = local()
            .filter_map(|f| {
                let spec = &f.entry.spec.functions[f.function_index];
                Some((
                    spec.verification_cases_file.clone()?,
                    spec.name.clone(),
                    crate::qrf::enabled(spec),
                ))
            })
            .collect();
        Self {
            slug: entry.slug.clone(),
            summary: entry.spec.source.summary.clone(),
            territory: entry.spec.scope.territory.clone(),
            names: entry
                .spec
                .functions
                .iter()
                .map(|f| f.name.clone())
                .collect(),
            formulas,
            enums,
            callbacks,
            policies: Vec::new(),
            python: public_python(entry, functions),
            dense: crate::neural::public::has_model(entry),
            qrf: entry.spec.functions.iter().any(crate::qrf::enabled),
        }
    }
}

#[cfg(test)]
fn formula_metadata(functions: &[CompiledFunction]) -> Vec<Source> {
    group_by_source(functions)
        .into_values()
        .map(|group| Source::new(&group[0].entry, functions))
        .collect()
}

pub(crate) fn local(
    entries: Vec<crate::model::Entry>,
) -> anyhow::Result<(Vec<Source>, Vec<Output>)> {
    let all = compile::functions(entries.clone())?;
    let tolerances = Tolerances::new(&all);
    let mut metadata = entries
        .iter()
        .map(|entry| Source::new(entry, &all))
        .collect::<Vec<_>>();
    metadata[0].policies = tolerances.policies();
    let python_tests = python::render_tests(&all, &tolerances);
    let verification = crate::qrf::verification::render(&all, &tolerances)?;
    let rust_tests = rust::verification::local(&all, &tolerances);
    let compiled = all.into_iter().filter(formula).collect::<Vec<_>>();
    let reference_python = reference::python::local(&entries, &compiled);
    let mut reference_c = reference::c::local(&compiled)?;
    let mut reference_cpp = reference::cpp::local(&compiled)?;
    let mut rust = rust::local(&compiled)?;
    let mut python = python::local(&compiled)?;
    let mut native = native::local(&compiled, &tolerances)?;
    let formula_sources = compiled.iter().map(|f| f.entry.slug.as_str()).collect();
    let mut models = crate::neural::public::local(&entries, &formula_sources, &tolerances)?;
    if let Some(mut qrf) = crate::qrf::render(&entries)? {
        for entry in entries.iter().filter(|e| {
            formula_sources.contains(e.slug.as_str())
                && e.spec.functions.iter().any(crate::qrf::enabled)
        }) {
            qrf_mixed::combine(
                entry,
                &mut qrf,
                &mut rust,
                &mut native,
                &mut python.wrappers,
                &mut reference_c,
                &mut reference_cpp,
            );
        }
        models.append(qrf);
    }
    rust.extend(models.rust);
    native.c_tests.extend(models.c_tests);
    native.cpp_tests.extend(models.cpp_tests);
    native.c_headers.extend(models.c);
    native.cpp_modules.extend(models.cpp);
    python.extension.extend(models.extension);
    python.wrappers.extend(models.python);
    reference_c.extend(models.c_docs);
    reference_cpp.extend(models.cpp_docs);
    native.c_tests.extend(verification.c_tests);
    native.cpp_tests.extend(verification.cpp_tests);
    Ok((
        metadata,
        vec![
            Output::new(&output::CATALOG, catalog::local(&entries)),
            Output::new(&output::REFERENCE_C, reference_c),
            Output::new(&output::REFERENCE_CPP, reference_cpp),
            Output::new(&output::REFERENCE_PYTHON, reference_python),
            Output::new(&output::RUST, rust),
            Output::new(&output::RUST_TEST, rust_tests),
            Output::new(&output::PYTHON_EXTENSION, python.extension),
            Output::new(&output::PYTHON_WRAPPER, python.wrappers),
            Output::new(&output::PYTHON_TEST, python_tests),
            Output::new(&output::NATIVE_C, native.c_headers),
            Output::new(&output::NATIVE_CMAKE, models.cmake),
            Output::new(&output::NATIVE_CPP_MODULE, native.cpp_modules),
            Output::new(&output::NATIVE_C_TEST, native.c_tests),
            Output::new(&output::NATIVE_CPP_TEST, native.cpp_tests),
        ],
    ))
}

pub(crate) fn shared(
    entries: &[Source],
    definitions: &[crate::specs::DefinitionDocument],
) -> anyhow::Result<Vec<Output>> {
    let mut names = BTreeMap::new();
    let mut shared = Shared::new();
    let mut seen = std::collections::BTreeSet::new();
    for entry in entries {
        for name in &entry.names {
            if let Some(previous) = names.insert(name, &entry.slug) {
                anyhow::bail!("duplicate function {name} in {previous} and {}", entry.slug);
            }
        }
        for (module, name) in &entry.enums {
            if seen.insert((module, name)) {
                let definition = definitions
                    .iter()
                    .find(|d| d.module == *module)
                    .and_then(|d| d.definitions.iter().find(|e| e.enum_type.name == *name))
                    .ok_or_else(|| anyhow::anyhow!("unknown definition {module}.{name}"))?;
                shared.entry(module).or_default().push(definition);
            }
        }
    }
    let formulas = entries
        .iter()
        .filter(|e| !e.formulas.is_empty())
        .collect::<Vec<_>>();
    let slugs = formulas.iter().map(|e| e.slug.as_str()).collect::<Vec<_>>();
    let catalog = catalog::shared(entries, definitions);
    let tolerances = Tolerances::merge(entries)?;
    let mut reference_c = reference::c::shared(&formulas, &shared)?;
    let mut reference_cpp = reference::cpp::shared(&formulas, &shared)?;
    let reference_python = reference::python::shared(entries, &shared);
    let mut rust = rust::shared(&shared, &slugs, definitions);
    let python = python::shared(&shared, &formulas, definitions);
    let (mut c_headers, mut cpp_modules) = native::shared(&shared, &slugs, definitions);
    let dense = entries.iter().any(|e| e.dense);
    let qrf = entries.iter().any(|e| e.qrf);
    if dense || qrf {
        let sources = entries
            .iter()
            .filter(|e| e.formulas.is_empty() && (e.dense || e.qrf))
            .collect::<Vec<_>>();
        let lib = rust
            .iter_mut()
            .find(|f| f.path == Path::new("lib.rs"))
            .unwrap();
        if dense {
            lib.contents.push_str("\nmod dense_models;\n");
        }
        if qrf {
            lib.contents.push_str("\npub mod models;\n");
        }
        for entry in &sources {
            lib.contents.push_str(&format!("pub mod {};\n", entry.slug));
        }

        let includes = sources
            .iter()
            .map(|e| format!("#include <ptfkit/{}.h>\n", e.slug))
            .collect::<String>();
        let umbrella = c_headers
            .iter_mut()
            .find(|f| f.path == Path::new("ptfkit/ptfkit.h"))
            .unwrap();
        umbrella.contents = umbrella
            .contents
            .replace("\n#endif\n", &format!("\n{includes}#endif\n"));
        let umbrella = cpp_modules
            .iter_mut()
            .find(|f| f.path == Path::new("ptfkit.cppm"))
            .unwrap();
        for entry in &sources {
            umbrella
                .contents
                .push_str(&format!("\nexport import ptfkit.{};\n", entry.slug));
        }
        for (files, directory) in [
            (&mut reference_c, "headers"),
            (&mut reference_cpp, "modules"),
        ] {
            let index = files
                .iter_mut()
                .find(|f| f.path == Path::new("index.md"))
                .unwrap();
            for entry in &sources {
                index.contents.push_str(&format!(
                    "\n- [{}]({directory}/{}.md)\n",
                    entry.slug, entry.slug
                ));
            }
        }
    }
    if dense {
        let models = crate::neural::public::shared();
        rust.extend(models.rust);
        c_headers.extend(models.c);
        cpp_modules.extend(models.cpp);
    }
    Ok(vec![
        Output::new(&output::CATALOG, catalog.sources),
        Output::new(&output::CATALOG_DEFINITIONS, catalog.definitions),
        Output::new(&output::REFERENCE_C, reference_c),
        Output::new(&output::REFERENCE_CPP, reference_cpp),
        Output::new(&output::REFERENCE_PYTHON, reference_python),
        Output::new(&output::RUST, rust),
        Output::new(
            &output::RUST_TEST,
            vec![rust::verification::registry(entries), tolerances.rust()],
        ),
        Output::new(&output::PYTHON_EXTENSION, python.extension),
        Output::new(&output::PYTHON_WRAPPER, python.wrappers),
        Output::new(&output::PYTHON_TEST, vec![tolerances.python()]),
        Output::new(&output::NATIVE_C, c_headers),
        Output::new(&output::NATIVE_CPP_MODULE, cpp_modules),
        Output::new(&output::NATIVE_TEST_SUPPORT, vec![tolerances.native()]),
    ])
}

// QRF collections share consecutive model IDs and one computation table.
pub(crate) fn groups(entries: Vec<crate::model::Entry>) -> Vec<Vec<crate::model::Entry>> {
    let (qrf, other): (Vec<_>, Vec<_>) = entries
        .into_iter()
        .partition(|e| e.spec.functions.iter().any(crate::qrf::enabled));
    let mut groups = other.into_iter().map(|e| vec![e]).collect::<Vec<_>>();
    if !qrf.is_empty() {
        groups.push(qrf);
    }
    groups
}

/// Regenerate every target and fail when that changes a codegen-owned file.
pub(crate) fn check_generated(root: &Path, loaded: LoadedSpecifications) -> anyhow::Result<()> {
    let before = output::snapshot_generated(root)?;
    run(root, loaded)?;
    output::assert_unchanged(root, before)
}

pub(crate) fn run(root: &Path, loaded: LoadedSpecifications) -> anyhow::Result<()> {
    let mut sources = Vec::new();
    let mut outputs = Vec::new();
    for group in groups(loaded.entries) {
        let (metadata, files) = local(group)?;
        sources.extend(metadata);
        outputs.extend(files);
    }
    sources.sort_by(|a, b| a.slug.cmp(&b.slug));
    outputs.extend(shared(&sources, &loaded.definitions)?);
    for layout in output::LAYOUTS {
        if !outputs.iter().any(|o| std::ptr::eq(o.layout, layout)) {
            outputs.push(Output::new(layout, Vec::new()));
        }
    }
    output::commit(root, outputs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_case_values_do_not_change_rendered_tests() {
        let mut function = crate::test_support::functions().remove(0);
        let index = function.function_index;
        function.entry.spec.functions[index].verification_cases_file = Some("tests.yaml".into());
        let render_tests = |function: &CompiledFunction| {
            let functions = std::slice::from_ref(function);
            let tolerances = Tolerances::new(functions);
            let rust = rust::verification::render(functions, &tolerances)
                .into_iter()
                .map(|file| (file.path, file.contents))
                .collect::<BTreeMap<_, _>>();
            let native = native::render(functions).unwrap();
            let other = native
                .c_tests
                .into_iter()
                .chain(native.cpp_tests)
                .chain(python::render_tests(functions, &tolerances))
                .map(|file| file.contents)
                .collect::<Vec<_>>();
            (rust, other)
        };
        let original = render_tests(&function);
        assert!(original.0[Path::new("verification/generated/mod.rs")].contains("tests.yaml"));
        assert_eq!(original.1.len(), 3);
        assert!(original.1.iter().all(|test| test.contains("tests.yaml")));

        function.verification_cases[0].inputs[0] = crate::model::CompiledInput::Number(42.0);
        function.verification_cases[0].expected[0] = 123.0;
        let source = &mut function.entry.spec.functions[index];
        let input = source.inputs[0].name();
        source.verification_cases[0].inputs.insert(
            input.to_owned(),
            crate::model::VerificationInput::Number(42.0),
        );
        *source.verification_cases[0]
            .expected
            .values_mut()
            .next()
            .unwrap() = 123.0;
        assert_eq!(render_tests(&function), original);

        let mut extra = function.verification_cases[0].clone();
        extra.id = "additional_case".into();
        function.verification_cases.push(extra);
        let source = &mut function.entry.spec.functions[index];
        let mut extra = source.verification_cases[0].clone();
        extra.id = "additional_case".into();
        source.verification_cases.push(extra);
        assert_eq!(render_tests(&function), original);
    }

    #[test]
    fn rust_verification_groups_callbacks_by_source_and_suites_by_file() {
        let mut functions = crate::test_support::functions();
        for function in &mut functions {
            function.entry.spec.functions[function.function_index].verification_cases_file =
                Some("shared.yaml".into());
        }
        let files = rust::verification::render(&functions, &Tolerances::new(&functions))
            .into_iter()
            .map(|file| (file.path, file.contents))
            .collect::<BTreeMap<_, _>>();
        let registry = &files[Path::new("verification/generated/mod.rs")];
        assert_eq!(registry.matches("shared.yaml").count(), 1);
        let compact = registry.split_whitespace().collect::<String>();
        for slug in ["example2", "example10"] {
            let path = format!("verification/generated/{slug}.rs");
            let module = &files[Path::new(&path)];
            assert!(registry.contains(&format!("mod {slug};")));
            assert_eq!(module.matches("pub(super) fn ").count(), 2);
            assert!(module.contains("}\n\npub(super) fn "));
            for suffix in ["scalar", "record"] {
                let name = format!("calc_ptf_{slug}_{suffix}");
                assert!(module.contains(&format!("fn {name}(")));
                assert!(compact.contains(&format!("function!({slug}::{name})")));
            }
        }
    }

    #[test]
    fn shared_document_description_reaches_catalog_and_generated_modules() {
        let root = crate::test_support::fixture_root("shared-document-description");
        crate::test_support::copy_shared_definition_fixture(&root);
        let loaded = crate::specs::load_all(&root).unwrap();
        let catalog = catalog::render(&loaded.entries, &loaded.definitions);
        let page = catalog
            .definitions
            .iter()
            .find(|file| file.path == Path::new("soil.md"))
            .unwrap();
        assert!(
            page.contents
                .contains("Shared soil categories for test sources.")
        );
        assert!(page.contents.contains("### `SharedCategory`"));

        let functions = compile::functions(loaded.entries).unwrap();
        let rust = rust::render_with_definitions(&functions, &loaded.definitions).unwrap();
        let python = python::render_with_definitions(&functions, &loaded.definitions).unwrap();
        let native = native::render_with_definitions(
            &functions,
            &loaded.definitions,
            &Tolerances::new(&functions),
        )
        .unwrap();
        let expected = "Shared soil categories for test sources.";
        assert!(
            rust.iter()
                .find(|file| file.path == Path::new("soil.rs"))
                .unwrap()
                .contents
                .contains(expected)
        );
        assert!(
            python
                .wrappers
                .iter()
                .find(|file| file.path == Path::new("ptfkit/soil.py"))
                .unwrap()
                .contents
                .contains(&format!("\"\"\"{expected}\"\"\""))
        );
        assert!(
            native
                .c_headers
                .iter()
                .find(|file| file.path == Path::new("ptfkit/soil.h"))
                .unwrap()
                .contents
                .contains(expected)
        );
        assert!(
            native
                .cpp_modules
                .iter()
                .find(|file| file.path == Path::new("soil.cppm"))
                .unwrap()
                .contents
                .contains(expected)
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unreferenced_definition_document_still_has_a_catalog_page() {
        let root = crate::test_support::fixture_root("unused-definition-catalog");
        crate::test_support::copy_shared_definition_fixture(&root);
        let soil = std::fs::read_to_string(root.join("specs/definitions/soil.yaml")).unwrap();
        std::fs::write(
            root.join("specs/definitions/unused.yaml"),
            soil.replace(
                "Shared soil categories for test sources.",
                "Unused example categories.",
            ),
        )
        .unwrap();
        let loaded = crate::specs::load_all(&root).unwrap();
        let catalog = catalog::render(&loaded.entries, &loaded.definitions);
        let page = catalog
            .definitions
            .iter()
            .find(|file| file.path == Path::new("unused.md"))
            .unwrap();
        assert!(page.contents.contains("Unused example categories."));
        assert!(
            catalog
                .definitions
                .iter()
                .any(|file| file.path == Path::new("index.md")
                    && file.contents.contains("unused.md"))
        );
        let functions = compile::functions(loaded.entries).unwrap();
        assert!(
            !rust::render_with_definitions(&functions, &loaded.definitions)
                .unwrap()
                .iter()
                .any(|file| file.path == Path::new("unused.rs"))
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn external_cases_distinguish_shared_and_local_enum_parsers() {
        let root = crate::test_support::fixture_root("external-enum-parsers");
        crate::test_support::copy_shared_definition_fixture(&root);
        let mut entries = crate::load_validated_specifications(&root).unwrap();
        std::fs::remove_dir_all(root).unwrap();
        entries.retain(|entry| entry.slug == "first_source");
        for function in &mut entries[0].spec.functions {
            function.verification_cases_file = Some("cases.yaml".into());
        }

        let functions = compile::functions(entries).unwrap();
        let native = native::render(&functions).unwrap();
        let python = python::render_tests(&functions, &Tolerances::new(&functions));
        let c = &native.c_tests[0].contents;
        let cpp = &native.cpp_tests[0].contents;
        let py = &python[0].contents;

        assert!(c.contains("PTFKIT_TEST_ENUM(sample, category, ptfkit_soil_shared_category)"));
        assert!(c.contains("PTFKIT_TEST_ENUM(sample, category, first_source_shared_category)"));
        assert!(cpp.contains("ptfkit::soil::shared_category_from_string("));
        assert!(cpp.contains("ptfkit::first_source::shared_category_from_string("));
        assert!(py.contains(": _soil.SharedCategory.from_string"));
        assert!(py.contains(": SharedCategory.from_string"));
    }

    #[test]
    fn shared_enum_declarations_and_references_preserve_the_defining_module() {
        let root = crate::test_support::fixture_root("shared-rendering");
        crate::test_support::copy_shared_definition_fixture(&root);
        let entries = crate::load_validated_specifications(&root).unwrap();
        let functions = compile::functions(entries).unwrap();
        let native = native::render(&functions).unwrap();
        for (files, shared_path, first_path, second_path, declaration, reference) in [
            (
                rust::render(&functions).unwrap(),
                "soil.rs",
                "first_source.rs",
                "second_source.rs",
                "pubenumSharedCategory",
                "crate::soil::SharedCategory",
            ),
            (
                native.c_headers,
                "ptfkit/soil.h",
                "ptfkit/first_source.h",
                "ptfkit/second_source.h",
                "}ptfkit_soil_shared_category;",
                "ptfkit_soil_shared_categorycategory",
            ),
            (
                native.cpp_modules,
                "soil.cppm",
                "first_source.cppm",
                "second_source.cppm",
                "exportenumclassSharedCategory",
                "ptfkit::soil::SharedCategorycategory",
            ),
            (
                python::render(&functions).unwrap().wrappers,
                "ptfkit/soil.py",
                "ptfkit/first_source.py",
                "ptfkit/second_source.py",
                "classSharedCategory(Enum):",
                "_soil.SharedCategory",
            ),
        ] {
            let text = |path: &str| {
                let matches = files
                    .iter()
                    .filter(|file| file.path == Path::new(path))
                    .collect::<Vec<_>>();
                assert_eq!(matches.len(), 1, "expected one generated {path}");
                matches[0].contents.split_whitespace().collect::<String>()
            };
            assert_eq!(
                text(shared_path).matches(declaration).count(),
                1,
                "{shared_path}"
            );
            for path in [first_path, second_path] {
                assert!(
                    text(path).contains(reference),
                    "{path} must reference its shared type"
                );
            }
            assert!(
                !text(second_path).contains(declaration),
                "{second_path} must not redeclare the shared type"
            );
        }
        let python = python::render(&functions).unwrap().wrappers;
        let generated = |path: &str| {
            &python
                .iter()
                .find(|file| file.path == Path::new(path))
                .unwrap()
                .contents
        };
        assert!(
            generated("ptfkit/soil.py")
                .contains("from typing import TYPE_CHECKING\n\nfrom ptfkit.enums import EnumArray")
        );
        assert!(
            generated("ptfkit/first_source.py")
                .contains("message = 'expected SharedCategory or EnumArray[SharedCategory]'")
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
