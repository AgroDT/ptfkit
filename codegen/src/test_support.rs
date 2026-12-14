//! Small, controlled inputs for codegen tests; independent of the publication corpus.

use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::output::{GeneratedFile, Layout, Output};

static NEXT_ROOT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub(crate) fn fixture_root(label: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "ptfkit-codegen-specs-{label}-{}-{}",
        std::process::id(),
        NEXT_ROOT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    fs::create_dir_all(root.join("specs/functions")).unwrap();
    fs::create_dir_all(root.join("specs/payloads")).unwrap();
    fs::create_dir_all(root.join("specs/schema")).unwrap();
    fs::create_dir_all(root.join("specs/verification")).unwrap();
    for schema in ["ptf-spec", "definitions", "verification"] {
        let path = format!("specs/schema/{schema}.schema.json");
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(&path),
            root.join(path),
        )
        .unwrap();
    }
    fs::write(
        root.join("specs/quantities.yaml"),
        include_str!("fixtures/quantities.yaml"),
    )
    .unwrap();
    fs::write(
        root.join("specs/units.yaml"),
        include_str!("fixtures/units.yaml"),
    )
    .unwrap();
    root
}

pub(crate) fn write_cases(root: &Path, slug: &str, cases: &str) {
    fs::write(root.join(format!("specs/verification/{slug}.yaml")), cases).unwrap();
}

pub(crate) fn entries() -> Vec<crate::model::Entry> {
    let root = fixture_root("renderers");
    for slug in ["example1999", "example2000"] {
        write_cases(
            &root,
            slug,
            &include_str!("fixtures/verification/source.yaml").replace("example", slug),
        );
        fs::write(
            root.join(format!("specs/functions/{slug}.yaml")),
            include_str!("fixtures/source.yaml").replace("example", slug),
        )
        .unwrap();
    }
    let entries =
        crate::load_validated_specifications(&root).expect("test specifications validate");
    fs::remove_dir_all(root).unwrap();
    entries
}

pub(crate) fn copy_shared_definition_fixture(root: &Path) {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/fixtures/shared-definitions");
    fs::create_dir_all(root.join("specs/definitions")).unwrap();
    fs::copy(
        fixture.join("definitions/soil.yaml"),
        root.join("specs/definitions/soil.yaml"),
    )
    .unwrap();
    for source in ["first2026", "second2026"] {
        for directory in ["functions", "verification"] {
            let path = format!("{directory}/{source}.yaml");
            fs::copy(fixture.join(&path), root.join("specs").join(path)).unwrap();
        }
    }
}

pub(crate) fn files<'a>(outputs: &'a [Output], layout: &Layout) -> Vec<&'a GeneratedFile> {
    outputs
        .iter()
        .filter(|output| std::ptr::eq(output.layout, layout))
        .flat_map(|output| &output.files)
        .collect()
}

pub(crate) fn contents<'a>(files: &[&'a GeneratedFile], path: &str) -> &'a str {
    let mut matches = files
        .iter()
        .copied()
        .filter(|file| file.path == Path::new(path));
    let file = matches.next().unwrap_or_else(|| panic!("missing {path}"));
    assert!(matches.next().is_none(), "duplicate {path}");
    &file.contents
}

pub(crate) fn execute_rust(root: &Path, source: &str) {
    let path = root.join("generated.rs");
    let executable = root.join(format!("generated{}", std::env::consts::EXE_SUFFIX));
    fs::write(&path, source).unwrap();
    let compiled = std::process::Command::new("rustc")
        .args(["--edition=2024", "--deny=warnings"])
        .arg(&path)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let executed = std::process::Command::new(&executable).output().unwrap();
    assert!(
        executed.status.success(),
        "{}",
        String::from_utf8_lossy(&executed.stderr)
    );
}
