use ptfkit::soil::UsdaTextureClass;
use ptfkit::szabo_weynants_weber2021::Awc;
use ptfkit::williams1992::TextureClass;
use ptfkit::zhang_schaap2017::{Estimate, ModelError};

#[test]
fn shared_and_local_enums_accept_yaml_names() {
    assert_eq!("loamy_sand".parse(), Ok(UsdaTextureClass::LoamySand));
    assert_eq!("class_1".parse(), Ok(TextureClass::Class1));
    assert!("1".parse::<TextureClass>().is_err());
}

#[test]
fn unknown_names_report_the_type_and_original_input() {
    for input in [
        "",
        "unknown",
        "LoamySand",
        "LOAMY_SAND",
        "Loamy sand",
        " loamy_sand",
        "loamy_sand ",
    ] {
        let error = input.parse::<UsdaTextureClass>().unwrap_err();
        assert!(error.contains("UsdaTextureClass"), "{error}");
        assert!(error.contains(&format!("{input:?}")), "{error}");
    }
}

#[test]
fn model_enums_accept_their_documented_names() {
    assert_eq!("auto".parse(), Ok(Awc::Auto));
    assert_eq!("AWC_PTF01".parse(), Ok(Awc::Ptf01));
    assert!("ptf01".parse::<Awc>().is_err());
    assert!(matches!("log10".parse(), Ok(Estimate::Log10)));
    assert!(matches!("input".parse(), Ok(ModelError::Input)));
}
