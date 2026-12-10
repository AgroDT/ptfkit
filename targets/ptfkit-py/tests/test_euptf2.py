"""Exercise prepared EU-PTF v2 calculations."""

from __future__ import annotations

from os import environ
from typing import TYPE_CHECKING

import numpy as np
import pytest

from _helpers import qrf_model
from ptfkit.models import Awc, Awc2, Euptf2, Euptf2Inputs, Fc, ModelInputError
from ptfkit.szabo_weynants_weber2021 import Euptf2Awc2Statistics, PreparedAwc2


if TYPE_CHECKING:
    from pathlib import Path

    from numpy.typing import NDArray


def test_from_dir_loads_only_the_requested_forest(tmp_path: Path):
    # The published AWC_2_PTF01 contract uses 200 roots and an identity output transform.
    # Leaf-only trees with identical responses make the mean and all quantiles exact.
    forest = np.zeros(
        200,
        dtype=[
            ('left', '<u4'),
            ('right', '<u4'),
            ('feature', '<u4'),
            ('value', '<f8'),
            ('sample', '<f8'),
        ],
    )
    forest['value'] = 0.125
    forest['sample'] = 0.25
    directory = tmp_path / 'weights-\u571f\u58e4'
    directory.mkdir()
    path = directory / 'awc_2_ptf01.npy'
    np.save(path, forest)

    def predict() -> Euptf2Awc2Statistics[float] | Euptf2Awc2Statistics[NDArray[np.floating]]:
        inputs = Euptf2Inputs(ussand=50.0, ussilt=30.0, usclay=20.0, depth_m=0.1)
        return Euptf2.from_dir(directory).prepare_awc2(Awc2.PTF01, inputs).calc()

    assert predict() == (0.125, 0.25, 0.25, 0.25, 0.25, 0.25)

    def unaligned() -> NDArray[np.float64]:
        return np.ndarray((2,), dtype=np.float64, buffer=bytearray(17), offset=1)

    sand = unaligned()
    sand[:] = [40.0, 50.0]
    prepared = Euptf2.from_dir(directory).prepare_awc2(
        Awc2.PTF01, Euptf2Inputs(sand, 30.0, 20.0, 0.1)
    )
    out = Euptf2Awc2Statistics(*(unaligned() for _ in range(6)))
    assert prepared.calc(out=out) is out
    for field, expected in zip(out, (0.125, 0.25, 0.25, 0.25, 0.25, 0.25), strict=True):
        np.testing.assert_array_equal(field, [expected, expected])

    path.write_bytes(path.read_bytes()[:-1])
    with pytest.raises(OSError, match=r'awc_2_ptf01\.npy'):
        predict()


@pytest.mark.qrf
def test_auto_uses_the_published_model_for_each_target():
    euptf2 = qrf_model(Euptf2, 'szabo_weynants_weber2021')
    inputs = Euptf2Inputs(1.0, 53.0, 46.0, 60.0, oc=1.69)

    # Table 11 recommends different PTFs for these two targets with OC.
    awc2 = euptf2.prepare_awc2(Awc2.AUTO, inputs)
    awc = euptf2.prepare_awc(Awc.AUTO, inputs)
    assert awc2.ptf() is Awc2.PTF02
    assert awc.ptf() is Awc.PTF01
    assert awc2.calc().mean == pytest.approx(0.264304384920635, abs=1e-12)
    assert awc.calc().mean == pytest.approx(0.158020273809524, abs=1e-12)


def test_published_recommendation_with_a_missing_predictor_fails_in_prepare(tmp_path: Path):
    inputs = Euptf2Inputs(1.0, 53.0, 46.0, 60.0, bd=1.3, ph_h2o=6.5, cec=10.0)

    with pytest.raises(ModelInputError, match='FC_PTF11: missing predictor caco3'):
        Euptf2.from_dir(tmp_path).prepare_fc(Fc.AUTO, inputs)


@pytest.mark.qrf
def test_prepared_batch_broadcasts_strided_inputs_and_writes_strided_out():
    path = environ.get('PTFKIT_EUPTF2_WEIGHTS_DIR')
    if path is None:
        pytest.skip('set PTFKIT_EUPTF2_WEIGHTS_DIR to run EU-PTF v2 verification')

    def prepare() -> PreparedAwc2:
        euptf2 = Euptf2.from_dir(path)
        inputs = Euptf2Inputs(
            ussand=np.array([1.0, 3.4])[::-1, None],
            ussilt=np.array([53.0, 58.1])[::-1, None],
            usclay=np.array([46.0, 38.6])[::-1, None],
            depth_m=np.array([[60.0, 60.0], [20.0, 20.0]])[::-1],
            oc=np.array([1.69, 3.16])[::-1, None],
        )
        return euptf2.prepare_awc2(Awc2.PTF02, inputs)

    prepared = prepare()
    out = Euptf2Awc2Statistics(*(np.empty((2, 4))[:, ::2] for _ in range(6)))
    assert prepared.calc(out=out) is out
    # The first two independent R reference rows, reversed and broadcast.
    np.testing.assert_allclose(
        out.mean,
        [[0.211745000793651, 0.211745000793651], [0.264304384920635, 0.264304384920635]],
        atol=1e-12,
        rtol=0,
    )
    np.testing.assert_allclose(out.q50, [[0.211, 0.211], [0.209, 0.209]], atol=1e-12, rtol=0)
