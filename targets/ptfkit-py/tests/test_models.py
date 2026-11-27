"""Bundled model initialization and NumPy array behavior."""

import sys
import threading
from pathlib import Path

import numpy as np
import pytest

from ptfkit import _zhang_schaap2017 as _models
from ptfkit import zhang_schaap2017 as api
from ptfkit.zhang_schaap2017 import ModelInputError, Rosetta3, Rosetta3Statistics


def test_bundled_rosetta_runs_without_a_model_file(tmp_path: Path, monkeypatch: pytest.MonkeyPatch):
    monkeypatch.chdir(tmp_path)
    Rosetta3().calc_ptf_zhang2017_mod2(sand=30, silt=30, clay=40)


@pytest.fixture(scope='module')
def rosetta_model():
    return Rosetta3()


@pytest.mark.parametrize('estimate', list(api.Estimate))
def test_rosetta_broadcasts_into_strided_outputs(rosetta_model: Rosetta3, estimate: api.Estimate):
    method = rosetta_model.calc_ptf_zhang2017_mod2
    sands = np.array([30.0, 50.0])[::-1]
    silts = 80.0 - sands
    expected = np.array(
        [
            method(sand=float(sand), silt=float(silt), clay=20, estimate=estimate)
            for sand, silt in zip(sands, silts, strict=True)
        ]
    )
    out = Rosetta3Statistics(*(np.empty((3, 4))[::-1, ::-2].T for _ in range(14)))
    result = method(
        sand=sands[:, None], silt=silts[:, None], clay=np.full(3, 20), estimate=estimate, out=out
    )
    for i, (actual, target) in enumerate(zip(result, out, strict=True)):
        assert actual is target
        np.testing.assert_array_equal(actual, np.repeat(expected[:, i, None], 3, axis=1))


def test_named_rosetta_rejects_invalid_samples_and_shapes(rosetta_model: Rosetta3):
    method = rosetta_model.calc_ptf_zhang2017_mod2
    with pytest.raises(ModelInputError):
        method(sand=[30, 30], silt=[30, float('nan')], clay=40)
    with pytest.raises(ValueError, match='shape mismatch'):
        method(sand=[30, 30], silt=[30, 30, 30], clay=40)
    with pytest.raises(ValueError, match='out must contain'):
        method(sand=30, silt=30, clay=40, out=(np.empty(2),))  # ty: ignore[invalid-argument-type]
    empty = method(sand=[], silt=30, clay=40)
    assert all(np.shape(field) == (0,) for field in empty.mean + empty.stddev)


def test_rosetta_native_batch_uses_named_outputs_without_full_result_allocation(
    rosetta_model: Rosetta3, monkeypatch: pytest.MonkeyPatch
):

    expected = rosetta_model.calc_ptf_zhang2017_mod2(sand=30, silt=30, clay=40)
    storage = np.empty((6, 14))
    out = Rosetta3Statistics(*(storage[::-2, i] for i in range(14)))

    def forbidden(*_args: object, **_kwargs: object) -> None:
        pytest.fail('batch inference allocated a full result or called the scalar bridge')

    monkeypatch.setattr(np, 'empty', forbidden)
    monkeypatch.setattr(_models, 'evaluate', forbidden)
    result = rosetta_model.calc_ptf_zhang2017_mod2(sand=[30] * 3, silt=30, clay=40, out=out)
    monkeypatch.undo()
    assert isinstance(result, tuple)
    assert result._fields == out._fields
    for actual, target, value in zip(result, out, expected, strict=True):
        assert actual is target
        np.testing.assert_allclose(actual, value, rtol=1e-12, atol=1e-11)


def test_rosetta_batch_preserves_overlapping_predictors(rosetta_model: Rosetta3):
    expected = rosetta_model.calc_ptf_zhang2017_mod2(sand=30, silt=30, clay=40)
    sand = np.full(3, 30.0)
    out = Rosetta3Statistics(sand[::-1], *(np.empty(3) for _ in range(13)))
    result = rosetta_model.calc_ptf_zhang2017_mod2(sand=sand, silt=30, clay=40, out=out)
    np.testing.assert_allclose(result.theta_r_mean, expected.theta_r_mean, rtol=1e-12, atol=1e-11)
    np.testing.assert_allclose(result.k_0_mean, expected.k_0_mean, rtol=1e-12, atol=1e-11)


def test_rosetta_rejects_unusable_output_buffers(rosetta_model: Rosetta3):
    method = rosetta_model.calc_ptf_zhang2017_mod2
    for out in [
        Rosetta3Statistics(*(np.empty(2, dtype=np.int64) for _ in range(14))),
        Rosetta3Statistics(*(np.broadcast_to(0.0, (2,)) for _ in range(14))),
    ]:
        with pytest.raises(ValueError, match='writable floating-point'):
            method(sand=[30, 30], silt=30, clay=40, out=out)  # ty: ignore[invalid-argument-type]
    shared = np.empty(2)
    with pytest.raises(ValueError, match='overlap'):
        method(
            sand=[30, 30], silt=30, clay=40, out=Rosetta3Statistics(*(shared for _ in range(14)))
        )


def test_rosetta_public_interface_is_method_only():
    for name in ('predict', 'load', 'from_bytes', 'model'):
        assert not hasattr(Rosetta3, name)
    for level in range(2, 6):
        assert not hasattr(api, f'calc_ptf_zhang2017_mod{level}')


def test_rosetta_converts_float32_output_buffers(rosetta_model: Rosetta3):
    expected = rosetta_model.calc_ptf_zhang2017_mod2(sand=30, silt=30, clay=40)
    out = Rosetta3Statistics(*(np.empty(2, dtype=np.float32) for _ in range(14)))
    result = rosetta_model.calc_ptf_zhang2017_mod2(sand=[30, 30], silt=30, clay=40, out=out)
    assert result is out
    np.testing.assert_allclose(result.theta_r_mean, expected.theta_r_mean, rtol=1e-6)
    np.testing.assert_allclose(result.k_0_mean, expected.k_0_mean, rtol=1e-6)


def test_rosetta_native_batch_releases_the_gil(rosetta_model: Rosetta3):
    inputs = [np.full(512, value) for value in (30.0, 30.0, 40.0)]
    outputs = Rosetta3Statistics(*(np.empty(512) for _ in range(14)))
    parked, start, progressed = threading.Event(), threading.Event(), threading.Event()

    def worker() -> None:
        parked.set()
        start.wait()
        progressed.set()

    thread = threading.Thread(target=worker)
    thread.start()
    parked.wait()
    interval = sys.getswitchinterval()
    try:
        # Prevent periodic Python thread switches from satisfying the assertion.
        sys.setswitchinterval(60)
        start.set()
        assert not progressed.is_set()
        _models.batch(rosetta_model._handle, 0, 0, inputs, outputs)  # noqa: SLF001
        assert progressed.is_set()
    finally:
        sys.setswitchinterval(interval)
        start.set()
        thread.join(timeout=2)


@pytest.mark.parametrize(
    ('level', 'inputs', 'valid'),
    [
        (2, [39, 40, 20], True),
        (2, [41, 40, 20], True),
        (2, [38.99, 40, 20], False),
        (2, [41.01, 40, 20], False),
        (3, [40, 40, 20, 0.5], True),
        (3, [40, 40, 20, 2.0], True),
        (3, [40, 40, 20, 2.01], False),
        (5, [40, 40, 20, 1.4, 0.3, 0.3], False),
        *[(2, [value, 40, 20], False) for value in [float('nan'), float('inf'), -float('inf')]],
    ],
)
def test_generated_rosetta_validation_boundaries(
    rosetta_model: Rosetta3, level: int, inputs: list[float], *, valid: bool
):
    names = ('sand', 'silt', 'clay', 'bulk_density', 'theta_33', 'theta_1500')[: level + 1]
    method = getattr(rosetta_model, f'calc_ptf_zhang2017_mod{level}')
    predictors = dict(zip(names, inputs, strict=True))
    if valid:
        assert len(method(**predictors)) == 14
    else:
        with pytest.raises(ModelInputError):
            method(**predictors)
