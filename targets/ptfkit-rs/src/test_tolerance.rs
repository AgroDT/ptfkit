pub(crate) fn resolved_tolerance(expected: f64, absolute: f64, relative: f64) -> f64 {
    absolute.max(relative * expected.abs()).max(1e-14)
}
