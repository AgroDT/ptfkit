"""EU-PTF v2 model API."""

from ptfkit._models import ModelInputError
from ptfkit.szabo_weynants_weber2021 import (
    HF_REPOSITORY,
    HF_REVISION,
    WEIGHT_FILES,
    Awc,
    Awc2,
    Fc,
    Fc2,
    Ks,
    Mvg,
    QrfCollection,
    QrfInputs,
    Ths,
    Vg,
    Wp,
)


__all__ = [
    'Awc',
    'Awc2',
    'Euptf2',
    'Euptf2Inputs',
    'Fc',
    'Fc2',
    'Ks',
    'ModelInputError',
    'Mvg',
    'Ths',
    'Vg',
    'Wp',
]

Euptf2Inputs = QrfInputs


class Euptf2(QrfCollection):
    """Prepare and evaluate EU-PTF v2 pedotransfer functions."""

    _hf_source = (HF_REPOSITORY, HF_REVISION, (*WEIGHT_FILES, 'LICENSE'))
