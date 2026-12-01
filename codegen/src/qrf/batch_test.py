# ruff: noqa: ANN001, ANN201, ANN202, ANN206, D102, E402, INP001, PT009, PT027, S603, SLF001
"""Exercise generated public wrappers against independently specified tiny forests."""

import os
import subprocess
import sys
import sysconfig
import threading
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path
from unittest.mock import patch


# Avoid installed editable-package finders shadowing the generated fixture.
purelib = sys.argv.pop()
sys.path.insert(0, purelib)
import numpy as np


root = Path(sys.argv.pop())
package = root / 'targets/ptfkit-py/src/ptfkit'
command = [
    'clang',
    '-shared',
    '-I',
    sysconfig.get_path('include'),
    '-I',
    str(root / 'targets/ptfkit-native/include'),
    str(package / '_models.c'),
    '-o',
    str(package / ('_models' + sysconfig.get_config_var('EXT_SUFFIX'))),
]
if sys.platform == 'win32':
    library = f'python{sys.version_info.major}{sys.version_info.minor}'
    if sysconfig.get_config_var('Py_GIL_DISABLED'):
        library += 't'
    command += ['-L', str(Path(sys.base_prefix) / 'libs'), '-l' + library]
else:
    command += ['-fPIC', '-lm']
    if sys.platform == 'darwin':
        command += ['-undefined', 'dynamic_lookup']
subprocess.run(command, check=True, capture_output=True)
sys.path.insert(0, str(root / 'targets/ptfkit-py/src'))
from ptfkit import _models
from ptfkit.models import Euptf2Model, ModelInputError
from ptfkit.scalar2026 import ScalarStatistics, calc_ptf_scalar2026


class BatchTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.model = Euptf2Model.load('scalar', root / 'specs/models/controlled/scalar.ptfq')

    def check_fields(self, result, expected):
        for field, value in zip(result, expected, strict=True):
            np.testing.assert_allclose(field, value, rtol=1e-12, atol=1e-14)

    def test_generated_yaml_cases_use_real_models_or_explicitly_skip(self):
        code = """import sys
sys.path[:0]=sys.argv[1:3]
import pytest
options=[sys.argv[3],'-q','-o','addopts=','-o',
         'markers=qrf: external model verification','--junitxml='+sys.argv[4]]
raise SystemExit(pytest.main(options))
"""
        for mode in ('valid', 'unset', 'missing'):
            environment = dict(os.environ)
            environment.pop('PTFKIT_QRF_MODELS', None)
            if mode != 'unset':
                environment['PTFKIT_QRF_MODELS'] = str(
                    root / ('specs/models/controlled' if mode == 'valid' else 'missing-models')
                )
            report = root / f'pytest-{mode}.xml'
            result = subprocess.run(
                [
                    sys.executable,
                    '-S',
                    '-c',
                    code,
                    str(package.parent),
                    purelib,
                    str(root / 'targets/ptfkit-py/tests'),
                    str(report),
                ],
                env=environment,
                capture_output=True,
                text=True,
                check=False,
            )
            cases = list(ET.parse(report).iter('testcase'))  # noqa: S314
            self.assertEqual(len(cases), 6, result.stdout + result.stderr)
            if mode == 'missing':
                self.assertNotEqual(result.returncode, 0)
                self.assertTrue(all(case.find('failure') is not None for case in cases))
            elif mode == 'valid' and 'PTFKIT_QRF_EXPECT_MUTATION' in os.environ:
                self.assertNotEqual(result.returncode, 0)
                failures = [
                    case.find('failure') for case in cases if case.find('failure') is not None
                ]
                self.assertEqual(len(failures), 3, result.stdout + result.stderr)
                self.assertTrue(all('expected=100' in failure.text for failure in failures))
            else:
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertEqual(
                    sum(case.find('skipped') is not None for case in cases),
                    6 if mode == 'unset' else 0,
                )

    def test_scalars_and_broadcast(self):
        self.check_fields(
            self.model.calc_ptf_scalar2026(inputs=0, depth=30), [0.5, 0.23, 0.5, 0.77]
        )
        # Two trees have terminal means .4/.6 or .7/.6, samples .2/.8 or .9/.8.
        result = self.model.calc_ptf_scalar2026(inputs=np.zeros((2, 1)), depth=[30, 31])
        self.assertEqual(result.mean.shape, (2, 2))
        self.check_fields(
            result,
            [np.tile(v, (2, 1)) for v in ([0.5, 0.65], [0.23, 0.805], [0.5, 0.85], [0.77, 0.895])],
        )
        self.check_fields(
            calc_ptf_scalar2026(self.model, inputs=0, depth=[30]), [[0.5], [0.23], [0.5], [0.77]]
        )

    def test_composed_multivariate_outputs(self):
        model = Euptf2Model.load('controlled', root / 'specs/models/controlled/controlled.ptfq')
        result = model.calc_ptf_controlled2026(x=[0, 0], depth=29)
        # Fixed scientific verification values from controlled2026.yaml.
        expected = [
            4.16227766016838,
            3.1622776601683795,
            2.1622776601683795,
            0.759746926647958,
            2.6982436524617444,
            4.16227766016838,
            6.88843655355589,
            1.6982436524617444,
            3.1622776601683795,
            5.88843655355589,
            0.6982436524617444,
            2.1622776601683795,
            4.88843655355589,
        ]
        self.check_fields(result, [[value, value] for value in expected])

    def test_scalar_method_without_numpy(self):
        code = """import importlib.util, math, sys
sys.path.insert(0,sys.argv[1])
assert importlib.util.find_spec('numpy') is None
from ptfkit.models import Euptf2Model
model=Euptf2Model.load('scalar',sys.argv[2])
result=model.calc_ptf_scalar2026(inputs=0,depth=30)
assert all(math.isclose(a,b,abs_tol=1e-14) for a,b in zip(result,[.5,.23,.5,.77],strict=True))
"""
        subprocess.run(
            [
                sys.executable,
                '-I',
                '-S',
                '-c',
                code,
                str(package.parent),
                str(root / 'specs/models/controlled/scalar.ptfq'),
            ],
            check=True,
            capture_output=True,
        )

    def test_strided_out_without_scalar_dispatch_or_result_allocation(self):
        storage = [np.full((2, 6), -1.0) for _ in range(4)]
        out = ScalarStatistics(*(a[:, ::-2] for a in storage))
        with (
            patch.object(_models, 'euptf2_predict', side_effect=AssertionError('scalar dispatch')),
            patch.object(np, 'empty', side_effect=AssertionError('result allocation')),
        ):
            result = self.model.calc_ptf_scalar2026(
                inputs=np.zeros((2, 1)), depth=[30, 31, 30], out=out
            )
        self.assertIs(result, out)
        self.check_fields(
            result,
            [
                np.tile(v, (2, 1))
                for v in (
                    [0.5, 0.65, 0.5],
                    [0.23, 0.805, 0.23],
                    [0.5, 0.85, 0.5],
                    [0.77, 0.895, 0.77],
                )
            ],
        )
        for array in storage:
            np.testing.assert_array_equal(array[:, ::2], -1.0)

    def test_aliasing_copies_predictors_before_writing(self):
        storage = np.array([30.0, 31.0, 30.0, 31.0])
        out = ScalarStatistics(storage[::-1], *(np.empty(4) for _ in range(3)))
        result = self.model.calc_ptf_scalar2026(inputs=0, depth=storage, out=out)
        self.check_fields(
            result,
            [
                [0.5, 0.65, 0.5, 0.65],
                [0.23, 0.805, 0.23, 0.805],
                [0.5, 0.85, 0.5, 0.85],
                [0.77, 0.895, 0.77, 0.895],
            ],
        )

    def test_float_outputs_empty_and_zero_dimensional_inputs(self):
        for dtype in (np.float32, np.dtype('>f8')):
            out = ScalarStatistics(*(np.empty(2, dtype=dtype) for _ in range(4)))
            self.assertIs(self.model.calc_ptf_scalar2026(inputs=0, depth=[30, 31], out=out), out)
            for field, expected in zip(
                out, ([0.5, 0.65], [0.23, 0.805], [0.5, 0.85], [0.77, 0.895]), strict=True
            ):
                np.testing.assert_allclose(field, expected, rtol=1e-6)
        empty = self.model.calc_ptf_scalar2026(inputs=[], depth=[])
        self.assertEqual(empty.mean.shape, (0,))
        result = self.model.calc_ptf_scalar2026(inputs=np.array(0), depth=30)
        self.assertEqual(result.mean.shape, ())
        self.check_fields(result, [0.5, 0.23, 0.5, 0.77])

    def test_invalid_out_and_model_identity(self):
        for field in (np.empty(3), np.empty(2, dtype=int), np.broadcast_to(0.0, (2,))):
            with self.assertRaises(ValueError):
                self.model.calc_ptf_scalar2026(
                    inputs=0,
                    depth=[30, 31],
                    out=ScalarStatistics(field, *(np.empty(2) for _ in range(3))),
                )
        overlap = np.empty(2)
        with self.assertRaisesRegex(ValueError, 'overlap'):
            self.model.calc_ptf_scalar2026(
                inputs=0, depth=[30, 31], out=ScalarStatistics(*(overlap for _ in range(4)))
            )
        with self.assertRaisesRegex(ValueError, 'ScalarStatistics'):
            self.model.calc_ptf_scalar2026(inputs=0, depth=30, out=(np.empty(()),) * 4)
        with self.assertRaises(ModelInputError):
            self.model.calc_ptf_controlled2026(x=0, depth=[30])
        with self.assertRaises(ModelInputError):
            self.model.calc_ptf_scalar2026(inputs=0, depth=[np.nan])

    def test_native_buffers_are_validated(self):
        for inputs, outputs in (
            ([np.zeros(1)], [np.empty(1)] * 4),
            ([np.zeros(2)] * 2, [np.empty(1)] * 4),
            ([np.zeros(1, dtype=int)] * 2, [np.empty(1)] * 4),
        ):
            with self.assertRaises(ModelInputError):
                _models.euptf2_batch(self.model._handle, inputs, outputs, [0.05, 0.5, 0.95])

    def test_native_batch_releases_gil(self):
        inputs = [np.zeros(100_000), np.full(100_000, 30.0)]
        outputs = [np.empty(100_000) for _ in range(4)]
        parked, start, progressed = threading.Event(), threading.Event(), threading.Event()

        def worker():
            parked.set()
            start.wait()
            progressed.set()

        thread = threading.Thread(target=worker)
        thread.start()
        parked.wait()
        interval = sys.getswitchinterval()
        try:
            sys.setswitchinterval(60)
            start.set()
            self.assertFalse(progressed.is_set())
            _models.euptf2_batch(self.model._handle, inputs, outputs, [0.05, 0.5, 0.95])
            self.assertTrue(progressed.is_set())
        finally:
            sys.setswitchinterval(interval)
            start.set()
            thread.join(timeout=2)


unittest.main()
