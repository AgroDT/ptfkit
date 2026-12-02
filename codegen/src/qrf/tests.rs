use std::fs;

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
