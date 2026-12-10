from __future__ import annotations

import json
from enum import Enum
from functools import cache
from os import environ
from pathlib import Path
from typing import TYPE_CHECKING, NamedTuple, TypeVar, overload

import numpy as np
import pytest

from ptfkit.enums import EnumArray


if TYPE_CHECKING:
    from collections.abc import Mapping, Sequence
    from typing import Any

    from ptfkit._qrf import ForestCollection, ForestModel

    R = TypeVar('R', bound=NamedTuple)
    T = TypeVar('T', bound=ForestCollection | ForestModel)
    Expected = dict[str, float]
    VerificationCase = tuple[Mapping[str, Any], Expected] | tuple[Mapping[str, Any], Expected, Enum]
    VectorCasePart = tuple[dict[str, Any], Expected]
    VectorCaseScalar = tuple[*VectorCasePart, np.ndarray]
    VectorCaseTuple = tuple[*VectorCasePart, R]


@cache
def qrf_model(model: type[T], source: str) -> T:
    if source != 'szabo_weynants_weber2021':
        pytest.skip(f'weights directory not configured for {source}')

    directory = environ.get('PTFKIT_EUPTF2_WEIGHTS_DIR')
    if directory is None:
        pytest.skip('set PTFKIT_EUPTF2_WEIGHTS_DIR to run EU-PTF v2 verification')
    return model.from_dir(directory)


@cache
def _qrf_tables(source: str) -> dict[str, list[tuple[str, dict[str, float], dict[str, float]]]]:
    path = Path(__file__).parent / 'prepared' / f'{source}.json'
    return json.loads(path.read_bytes())


def load_qrf_cases(
    source: str, function: str
) -> tuple[list[tuple[dict[str, float], dict[str, float]]], list[str]]:
    rows = _qrf_tables(source)[function]
    return [(inputs, expected) for _, inputs, expected in rows], [case_id for case_id, _, _ in rows]


def assert_qrf_record(
    result: object,
    expected: Mapping[str, float],
    tolerances: Mapping[str, tuple[float, float, str, str, str]],
    *,
    index: int | None = None,
) -> None:
    assert expected.keys() == tolerances.keys()
    for name, value in expected.items():
        actual = getattr(result, name)
        if index is not None:
            actual = actual[index]
        absolute, relative, quantity, unit, source = tolerances[name]
        assert_close(
            actual,
            value,
            absolute=absolute,
            relative=relative,
            quantity=quantity,
            unit=unit,
            source=source,
        )


@overload
def prepare_vector_case(cases: Sequence[VerificationCase]) -> VectorCaseScalar: ...


@overload
def prepare_vector_case(
    cases: Sequence[VerificationCase], result_type: type[R]
) -> VectorCaseTuple: ...


def prepare_vector_case(
    cases: Sequence[VerificationCase],
    result_cls: type[R] | None = None,
) -> VectorCaseScalar | VectorCaseTuple:
    inputs, expected = cases[0][:2]
    vector_inputs = {
        name: (
            EnumArray._from_members(type(value), [value])  # noqa: SLF001
            if isinstance(value, Enum)
            else np.array([value])
        )
        for name, value in inputs.items()
    }
    out: np.ndarray | R
    if result_cls is None:
        out = np.empty(1, dtype=float)
    else:
        field_count = len(result_cls._fields)
        out = result_cls(*(np.empty(1, dtype=float) for _ in range(field_count)))
    return vector_inputs, expected, out


def assert_close(
    actual: object,
    expected: float,
    *,
    absolute: float,
    relative: float,
    quantity: str,
    unit: str,
    source: str,
) -> None:
    actual_float = float(actual)  # ty: ignore[invalid-argument-type]
    tolerance = resolved_tolerance(expected, absolute, relative)
    difference = abs(actual_float - expected)
    assert difference <= tolerance, (
        f'actual={actual_float}, expected={expected}, difference={difference}, '
        f'tolerance={tolerance}, quantity={quantity!r}, unit={unit!r}, source={source}'
    )


def resolved_tolerance(expected: float, absolute: float, relative: float) -> float:
    scientific_tolerance = max(absolute, relative * abs(expected))
    return max(scientific_tolerance, 1e-14)
