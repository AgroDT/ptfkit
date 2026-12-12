use std::io::ErrorKind;

use ptfkit::models::{Awc, Awc2, Euptf2, Euptf2BatchInputs, Euptf2Inputs, Fc};

#[test]
fn auto_uses_the_published_model_for_each_target() {
    const INPUTS: Euptf2Inputs = Euptf2Inputs::new(1.0, 53.0, 46.0, 60.0).with_oc(1.69);

    let Some(directory) = std::env::var_os("PTFKIT_EUPTF2_WEIGHTS_DIR") else {
        return;
    };
    let euptf2 = Euptf2::from_dir(directory);

    // Upstream Table 11 gives different recommendations for the two targets.
    let awc2 = euptf2.prepare_awc2(Awc2::Auto, &INPUTS).unwrap();
    let awc = euptf2.prepare_awc(Awc::Auto, &INPUTS).unwrap();
    assert_eq!(awc2.ptf(), Awc2::Ptf02);
    assert_eq!(awc.ptf(), Awc::Ptf01);
    assert!((awc2.calc().unwrap().mean - 0.264304384920635).abs() < 1e-12);
    assert!((awc.calc().unwrap().mean - 0.158020273809524).abs() < 1e-12);
}

#[test]
fn a_recommendation_with_a_missing_forest_predictor_fails_during_preparation() {
    let euptf2 = Euptf2::from_dir("unused");
    let inputs = Euptf2Inputs::new(1.0, 53.0, 46.0, 60.0)
        .with_bd(1.3)
        .with_ph_h2o(6.5)
        .with_cec(10.0);

    let error = euptf2.prepare_fc(Fc::Auto, &inputs).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidInput);
    assert_eq!(error.to_string(), "FC_PTF11: predictor caco3 is missing");
}

#[test]
fn prepare_batch_reports_the_required_column_with_an_incorrect_length() {
    let euptf2 = Euptf2::from_dir("unused");
    let batch = Euptf2BatchInputs::new(&[1.0, 3.4], &[53.0], &[46.0, 38.6], &[60.0, 20.0]);

    let error = euptf2.prepare_awc2_batch(Awc2::Ptf01, batch).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidInput);
    assert_eq!(
        error.to_string(),
        "AWC_2_PTF01: predictor ussilt has 1 rows, expected 2"
    );
}

#[test]
fn prepared_batch_matches_upstream_cases_in_order() {
    let Some(directory) = std::env::var_os("PTFKIT_EUPTF2_WEIGHTS_DIR") else {
        return;
    };
    let euptf2 = Euptf2::from_dir(directory);
    let batch = Euptf2BatchInputs::new(&[1.0, 3.4], &[53.0, 58.1], &[46.0, 38.6], &[60.0, 20.0]);
    let prepared = euptf2.prepare_awc2_batch(Awc2::Ptf01, batch).unwrap();

    let results = prepared.calc().unwrap();
    // Original R package means and medians for the first two verification rows.
    assert_eq!(results.len(), 2);
    assert!((results[0].mean - 0.206020837964712).abs() < 1e-12);
    assert!((results[1].mean - 0.180378117932625).abs() < 1e-12);
    assert!((results[0].q50 - 0.2085).abs() < 1e-12);
    assert!((results[1].q50 - 0.188).abs() < 1e-12);
}
