pub(crate) mod compare;

pub(crate) fn assert_close(
    actual: f64,
    expected: f64,
    absolute: f64,
    relative: f64,
    quantity: &str,
    unit: &str,
    source: &str,
) {
    compare::assert_case_close(
        actual, expected, absolute, relative, quantity, unit, source, "",
    );
}

mod comparator_tests {
    use super::assert_close;
    use super::compare::resolved_tolerance;

    #[rstest::rstest]
    #[case::absolute(4.0, 0.5, 0.0625, 0.5, [4.25, 4.5, 5.0])]
    #[case::relative(4.0, 0.125, 0.25, 1.0, [4.5, 5.0, 6.0])]
    #[case::negative(-4.0, 0.125, 0.25, 1.0, [-4.5, -5.0, -6.0])]
    #[case::zero(0.0, 0.125, 0.25, 0.125, [0.0625, 0.125, 0.25])]
    #[case::guard(0.0, 0.0, 0.0, 1e-14, [5e-15, 1e-14, 2e-14])]
    fn checks_independent_tolerances_and_boundaries(
        #[case] expected: f64,
        #[case] absolute: f64,
        #[case] relative: f64,
        #[case] tolerance: f64,
        #[case] samples: [f64; 3],
    ) {
        let [below, boundary, above] = samples;
        assert_eq!(resolved_tolerance(expected, absolute, relative), tolerance);
        for actual in [below, boundary] {
            assert_close(
                actual,
                expected,
                absolute,
                relative,
                "test value",
                "1",
                "registry",
            );
        }
        assert!(
            std::panic::catch_unwind(|| {
                assert_close(
                    above,
                    expected,
                    absolute,
                    relative,
                    "test value",
                    "1",
                    "registry",
                );
            })
            .is_err(),
            "above-threshold value must panic"
        );
    }
}

#[allow(dead_code)] // Used by generated QRF unit tests outside the EU-PTF v2 suite.
pub(crate) fn qrf_weights_dir(source: &str) -> Option<std::ffi::OsString> {
    match source {
        "szabo_weynants_weber2021" => std::env::var_os("PTFKIT_EUPTF2_WEIGHTS_DIR"),
        _ => None,
    }
}
