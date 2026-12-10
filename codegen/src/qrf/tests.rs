use std::fs;

#[test]
fn selection_rejects_a_model_from_a_different_target() {
    let root = crate::test_support::fixture_root("qrf-selection");
    let path = root.join("specs/functions/mixed2026.yaml");
    let fixture = include_str!("../fixtures/qrf/mixed2026.yaml").replace(
        "      name: scalar",
        "      name: scalar\n      target: VALUE",
    );
    let selection = "\
qrf_selection:
  required_predictors: []
  sets:
  - name: BASIC
    optional_predictors: [depth]
    models: {VALUE: scalar}
";
    fs::write(&path, format!("{selection}{fixture}")).unwrap();
    assert!(crate::load_validated_all(&root).is_ok());

    let selection = selection.replace("{VALUE: scalar}", "{OTHER: scalar}");
    fs::write(&path, format!("{selection}{fixture}")).unwrap();
    let error = crate::load_validated_all(&root).err().unwrap();
    assert!(matches!(
        error.downcast_ref::<super::selection::Error>(),
        Some(super::selection::Error::InvalidModel {
            set, model, target, ..
        }) if set == "BASIC" && model == "scalar" && target == "OTHER"
    ));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn mixed_source_keeps_formula_and_forest_bindings() {
    let root = crate::test_support::fixture_root("mixed-qrf");
    fs::write(
        root.join("specs/functions/mixed2026.yaml"),
        include_str!("../fixtures/qrf/mixed2026.yaml"),
    )
    .unwrap();
    fs::write(root.join("ruff.toml"), include_str!("../../../ruff.toml")).unwrap();
    fs::create_dir_all(root.join("targets/ptfkit-py")).unwrap();
    fs::write(
        root.join("targets/ptfkit-py/ruff.toml"),
        include_str!("../../../targets/ptfkit-py/ruff.toml"),
    )
    .unwrap();
    let specs = crate::load_validated_all(&root).unwrap();
    crate::targets::run(&root, specs).unwrap();
    for (path, symbol) in [
        ("targets/ptfkit-rs/src/mixed2026.rs", "pub use qrf::*"),
        (
            "targets/ptfkit-native/include/ptfkit/mixed2026.h",
            "ptfkit/detail/qrf_mixed2026.h",
        ),
        (
            "targets/ptfkit-native/cpp/mixed2026.cppm",
            "export import ptfkit.qrf_mixed2026;",
        ),
        (
            "targets/ptfkit-py/src/ptfkit/mixed2026.py",
            "from ._qrf_mixed2026 import ScalarStatistics",
        ),
    ] {
        let bindings = fs::read_to_string(root.join(path)).unwrap();
        assert!(bindings.contains("calc_ptf_example_scalar"), "{path}");
        assert!(bindings.contains(symbol), "{path}");
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn separate_collections_with_the_same_model_name_generate_separate_weight_manifests() {
    let root = crate::test_support::fixture_root("qrf-collections");
    for (name, fixture) in [
        ("alpha2026", include_str!("../fixtures/qrf/alpha2026.yaml")),
        ("beta2026", include_str!("../fixtures/qrf/beta2026.yaml")),
        ("mixed2026", include_str!("../fixtures/qrf/mixed2026.yaml")),
    ] {
        fs::write(root.join(format!("specs/functions/{name}.yaml")), fixture).unwrap();
    }
    fs::write(root.join("ruff.toml"), include_str!("../../../ruff.toml")).unwrap();
    fs::create_dir_all(root.join("targets/ptfkit-py")).unwrap();
    fs::write(
        root.join("targets/ptfkit-py/ruff.toml"),
        include_str!("../../../targets/ptfkit-py/ruff.toml"),
    )
    .unwrap();

    let specs = crate::load_validated_all(&root).unwrap();
    crate::targets::run(&root, specs).unwrap();

    let manifests = root.join("targets/ptfkit-native/cmake");
    for (slug, repository, revision, file) in [
        (
            "alpha2026",
            "collection/alpha",
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "forests/alpha.npy",
        ),
        (
            "beta2026",
            "collection/beta",
            "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
            "beta.npy",
        ),
    ] {
        let manifest = fs::read_to_string(manifests.join(format!("qrf_{slug}.cmake"))).unwrap();
        assert_eq!(
            manifest.lines().skip(1).collect::<Vec<_>>(),
            [
                format!("set(PTFKIT_QRF_REPO {repository:?})"),
                format!("set(PTFKIT_QRF_REVISION {revision:?})"),
                "set(PTFKIT_QRF_FILES".to_owned(),
                format!("    {file:?}"),
                ")".to_owned()
            ],
            "{slug}"
        );
    }

    assert!(!manifests.join("qrf_mixed2026.cmake").exists());
    let rust = fs::read_to_string(root.join("targets/ptfkit-rs/src/detail/qrf.rs")).unwrap();
    for (slug, file) in [
        ("alpha2026", "forests/alpha.npy"),
        ("beta2026", "beta.npy"),
        ("mixed2026", "scalar.npy"),
    ] {
        let symbol = format!("pub(crate) static QRF_{}:", slug.to_ascii_uppercase());
        let (_, models) = rust.split_once(&symbol).unwrap();
        let (table, _) = models.split_once("];").unwrap();
        assert!(table.contains(&format!("file: {file:?}")), "{slug}");
        assert_eq!(table.matches("name: \"scalar\"").count(), 1, "{slug}");
    }
    fs::remove_dir_all(root).unwrap();
}
