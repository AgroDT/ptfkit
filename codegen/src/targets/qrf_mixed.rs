//! Combine scientific bindings with formula bindings from the same publication.

use super::native;
use crate::{model::Entry, neural::public::Files, output::GeneratedFile};
use std::{collections::BTreeSet, fmt::Write, path::Path};

fn publication<'a>(files: &'a mut [GeneratedFile], path: &str) -> &'a mut GeneratedFile {
    files
        .iter_mut()
        .find(|f| f.path == Path::new(path))
        .unwrap()
}

pub(super) fn combine(
    entry: &Entry,
    qrf: &mut Files,
    rust: &mut [GeneratedFile],
    native: &mut native::OutputFiles,
    python: &mut [GeneratedFile],
    c_docs: &mut [GeneratedFile],
    cpp_docs: &mut [GeneratedFile],
) {
    let slug = &entry.slug;
    let path = format!("{slug}.rs");
    publication(&mut qrf.rust, &path).path = format!("{slug}/qrf.rs").into();
    writeln!(
        publication(rust, &path).contents,
        "\n#[path=\"{slug}/qrf.rs\"] mod qrf;\npub use qrf::*;"
    )
    .unwrap();

    let path = format!("ptfkit/{slug}.h");
    let header = format!("ptfkit/detail/qrf_{slug}.h");
    let model = publication(&mut qrf.c, &path);
    model.path = header.clone().into();
    let guard = format!("PTFKIT_{}_H", slug.to_ascii_uppercase());
    model.contents = model.contents.replace(&guard, &format!("{guard}_QRF"));
    writeln!(
        publication(&mut native.c_headers, &path).contents,
        "\n#include <{header}>"
    )
    .unwrap();

    let path = format!("{slug}.cppm");
    let module = format!("export module ptfkit.{slug};");
    let model = publication(&mut qrf.cpp, &path);
    model.path = format!("qrf_{slug}.cppm").into();
    model.contents = model
        .contents
        .replace(&module, &format!("export module ptfkit.qrf_{slug};"));
    let formula = publication(&mut native.cpp_modules, &path);
    formula.contents = formula.contents.replace(
        &module,
        &format!("{module}\nexport import ptfkit.qrf_{slug};"),
    );

    let path = format!("ptfkit/{slug}.py");
    publication(&mut qrf.python, &path).path = format!("ptfkit/_qrf_{slug}.py").into();
    let formula = publication(python, &path);
    let mut names = if entry.spec.qrf_selection.is_some() {
        BTreeSet::from(["QrfCollection".to_string(), "QrfInputs".to_string()])
    } else {
        BTreeSet::from(["QrfModel".to_string()])
    };
    for function in entry
        .spec
        .functions
        .iter()
        .filter(|f| crate::qrf::enabled(f))
    {
        names.insert(function.result_class().unwrap().to_string());
        if let Some(target) = function
            .implementation
            .as_ref()
            .and_then(|implementation| implementation.qrf_model.as_ref())
            .and_then(|model| model.target.as_deref())
            .filter(|_| entry.spec.qrf_selection.is_some())
        {
            let (_, selector) = crate::qrf::target_names(target);
            names.insert(format!("Prepared{selector}"));
            names.insert(selector);
        }
    }
    for name in names {
        writeln!(
            formula.contents,
            "from ._qrf_{slug} import {name} as {name}"
        )
        .unwrap();
    }

    for (files, extra, path) in [
        (c_docs, &mut qrf.c_docs, format!("headers/{slug}.md")),
        (cpp_docs, &mut qrf.cpp_docs, format!("modules/{slug}.md")),
    ] {
        let index = extra
            .iter()
            .position(|f| f.path == Path::new(&path))
            .unwrap();
        let model = extra.remove(index);
        if let Some((_, sections)) = model.contents.split_once("\n## ") {
            write!(publication(files, &path).contents, "\n## {sections}").unwrap();
        }
    }
}
