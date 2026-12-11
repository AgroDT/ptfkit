pub(crate) fn resolved_tolerance(expected: f64, absolute: f64, relative: f64) -> f64 {
    absolute.max(relative * expected.abs()).max(1e-14)
}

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
    let delta = resolved_tolerance(expected, absolute, relative);
    assert_eq!(delta, tolerance);
    for actual in [below, boundary] {
        assertables::assert_in_delta!(actual, expected, delta);
    }
    assert!(
        std::panic::catch_unwind(|| {
            assertables::assert_in_delta!(above, expected, delta);
        })
        .is_err(),
        "above-threshold value must panic"
    );
}

#[allow(dead_code)] // Used by generated QRF unit tests outside the EU-PTF v2 suite.
pub(crate) fn qrf_weights_dir(source: &str) -> Option<std::ffi::OsString> {
    match source {
        "szabo_weynants_weber2021" => std::env::var_os("PTFKIT_EUPTF2_WEIGHTS_DIR"),
        _ => None,
    }
}
