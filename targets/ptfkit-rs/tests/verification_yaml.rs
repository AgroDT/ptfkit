#[path = "verification/cases.rs"]
mod cases;
#[path = "../src/test_tolerance.rs"]
mod tolerance;

#[test]
fn selected_cases_can_reference_top_level_anchors() {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/verification/fixtures/anchors.yaml"
    );
    let function = "calc_ptf_jabro1992";
    let document = cases::CasesDir::new()
        .document(file, |name| name == function)
        .unwrap();

    let [case] = document[function].as_slice() else {
        panic!("expected one case");
    };
    assert_eq!(case.id, "loam");
    assert_eq!(case.input("silt").unwrap(), 38.72);
}
