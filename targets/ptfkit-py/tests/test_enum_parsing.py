import pytest

from ptfkit.enums import EnumParseError
from ptfkit.soil import UsdaTextureClass
from ptfkit.williams1992 import TextureClass
from ptfkit.zhang_schaap2017 import Estimate


def test_shared_and_local_enums_parse_yaml_names() -> None:
    assert UsdaTextureClass.from_string('loamy_sand') is UsdaTextureClass.LOAMY_SAND
    assert TextureClass.from_string('class_1') is TextureClass.CLASS_1
    assert TextureClass('1') is TextureClass.CLASS_1
    with pytest.raises(EnumParseError, match='TextureClass'):
        TextureClass.from_string('1')


@pytest.mark.parametrize(
    'value',
    ['', 'unknown', 'LoamySand', 'LOAMY_SAND', 'Loamy sand', ' loamy_sand', 'loamy_sand '],
)
def test_unknown_name_reports_type_and_original_input(value: str) -> None:
    with pytest.raises(EnumParseError, match='UsdaTextureClass') as error:
        UsdaTextureClass.from_string(value)
    assert isinstance(error.value, ValueError)
    assert repr(value) in str(error.value)


def test_estimate_parses_names_independently_of_numeric_values() -> None:
    assert Estimate.from_string('log10') is Estimate.LOG10
    assert Estimate.from_string('arithmetic') is Estimate.ARITHMETIC
    with pytest.raises(EnumParseError, match='Estimate'):
        Estimate.from_string('1')
