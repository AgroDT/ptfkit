pub(crate) fn resolved_tolerance(expected: f64, absolute: f64, relative: f64) -> f64 {
    absolute.max(relative * expected.abs()).max(1e-14)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn assert_case_close(
    actual: f64,
    expected: f64,
    absolute: f64,
    relative: f64,
    quantity: &str,
    unit: &str,
    source: &str,
    case_id: &str,
) {
    let tolerance = resolved_tolerance(expected, absolute, relative);
    assertables::assert_in_delta!(
        actual,
        expected,
        tolerance,
        "case={case_id}, quantity={quantity}, unit={unit}, source={source}"
    );
}
