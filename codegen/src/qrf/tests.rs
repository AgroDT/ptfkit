use std::fs;

#[test]
fn mixed_source_keeps_formula_and_forest_bindings() {
    let root = crate::test_support::fixture_root("mixed-qrf");
    let mut spec: serde_yaml::Value =
        serde_yaml::from_str(include_str!("../fixtures/qrf/scalar2026.yaml")).unwrap();
    let formula: serde_yaml::Value =
        serde_yaml::from_str(include_str!("../fixtures/source.yaml")).unwrap();
    spec["functions"]
        .as_sequence_mut()
        .unwrap()
        .push(formula["functions"][0].clone());
    fs::write(
        root.join("specs/functions/scalar2026.yaml"),
        serde_yaml::to_string(&spec).unwrap(),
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
        ("targets/ptfkit-rs/src/scalar2026.rs", "pub use qrf::*"),
        (
            "targets/ptfkit-native/include/ptfkit/scalar2026.h",
            "ptfkit/detail/qrf_scalar2026.h",
        ),
        (
            "targets/ptfkit-native/cpp/scalar2026.cppm",
            "export import ptfkit.qrf_scalar2026;",
        ),
        (
            "targets/ptfkit-py/src/ptfkit/scalar2026.py",
            "from ._qrf_scalar2026 import ScalarStatistics",
        ),
    ] {
        let bindings = fs::read_to_string(root.join(path)).unwrap();
        assert!(bindings.contains("calc_ptf_example_scalar"), "{path}");
        assert!(bindings.contains(symbol), "{path}");
    }
    fs::remove_dir_all(root).unwrap();
}
