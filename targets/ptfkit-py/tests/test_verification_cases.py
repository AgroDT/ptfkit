from __future__ import annotations

from typing import TYPE_CHECKING, NamedTuple

import numpy as np
import pytest

from _helpers import Tolerance, VerificationCases
from ptfkit.zhang_schaap2017 import Estimate


if TYPE_CHECKING:
    from pathlib import Path


STRICT = Tolerance(0.0, 0.0, 'test', '1', 'registry')


def test_yaml_case_names_and_numbers(tmp_path: Path) -> None:
    path = tmp_path / 'cases.yaml'
    path.write_text(
        """\
example:
  cases:
    - id: on
      inputs: &inputs {decimal: 010, octal: 0o12, binary: 0b11, hex: -0xff}
      expected: {x: 1e-5}
    - id: off
      inputs: *inputs
      expected: {x: 0.1}
      estimate: log10
""",
        encoding='utf-8',
    )
    cases = VerificationCases(
        str(path), 'example', parsers={}, tolerances={'x': STRICT}, estimate=Estimate.from_string
    )
    first, second = cases.params()
    assert (first.id, second.id) == ('on', 'off')
    inputs = {'decimal': 10.0, 'octal': 10.0, 'binary': 3.0, 'hex': -255.0}
    assert first.values == (inputs, {'x': 1e-5}, Estimate.ARITHMETIC)
    assert second.values == (inputs, {'x': 0.1}, Estimate.LOG10)
    vector, expected, out = cases.vector(use_out=False)
    assert vector['estimate'] is Estimate.ARITHMETIC
    np.testing.assert_array_equal(vector['decimal'], [10.0])
    assert expected == {'x': 1e-5}
    assert out is None

    _, expected, out = cases.vector(use_out=True)
    out[0] = 1e-5
    with pytest.raises(AssertionError, match='reuse out'):
        cases.assert_vector_result(out.copy(), expected, out)


class Pair(NamedTuple):
    left: np.ndarray
    right: np.ndarray


def test_record_checks_every_value_and_reuses_each_buffer(tmp_path: Path) -> None:
    path = tmp_path / 'record.yaml'
    path.write_text(
        """\
example:
  cases:
    - id: pair
      inputs: {x: 1}
      expected: {left: 2, right: 3}
""",
        encoding='utf-8',
    )
    cases = VerificationCases(
        str(path),
        'example',
        result_type=Pair,
        parsers={},
        tolerances={'left': Tolerance(0.5, 0.0, 'test', '1', 'registry'), 'right': STRICT},
    )
    _, expected, out = cases.vector(use_out=True)
    out.left[0] = 2.25
    out.right[0] = 3.0
    cases.assert_vector_result(Pair(out.left, out.right), expected, out)
    with pytest.raises(AssertionError, match=r'right.*reuse out'):
        cases.assert_vector_result(Pair(out.left, out.right.copy()), expected, out)

    out.right[0] = 3.25
    with pytest.raises(AssertionError, match=r'field: right'):
        cases.assert_vector_result(out, expected, out)
