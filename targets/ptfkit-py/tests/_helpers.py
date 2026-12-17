from __future__ import annotations

import json
from enum import Enum
from functools import cache, lru_cache
from os import environ
from pathlib import Path
from typing import TYPE_CHECKING, NamedTuple, TypeVar, overload

import numpy as np
import pytest
import yaml

from ptfkit.enums import EnumArray


if TYPE_CHECKING:
    from collections.abc import Callable, Mapping, Sequence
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


class VerificationCaseError(ValueError):
    def __init__(self, context: str, reason: str) -> None:
        super().__init__(f'{context}: {reason}')


_TESTS = Path(__file__).parent
_CASES_DIR = _TESTS.parents[2] / 'specs' / 'verification'
if not _CASES_DIR.is_dir():
    _CASES_DIR = _TESTS / 'verification' / 'data'

# Keep YAML scalars as text so IDs like "on" and "off" are not coerced to booleans.
_LOADER = getattr(yaml, 'CBaseLoader', yaml.BaseLoader)


def _number(value: str) -> float:
    if value.lstrip('+-').startswith(('0x', '0o', '0b')):
        return float(int(value, 0))
    return float(value)


# Functions sharing a YAML file reuse its most recently parsed document.
@lru_cache(maxsize=1)
def _verification_document(path: Path) -> dict[str, Any]:
    try:
        # BaseLoader only constructs strings, lists and mappings.
        document = yaml.load(path.read_bytes(), Loader=_LOADER)  # noqa: S506
    except (OSError, yaml.YAMLError) as exc:
        raise VerificationCaseError(str(path), str(exc)) from exc

    if not isinstance(document, dict):
        raise VerificationCaseError(str(path), 'expected a function mapping')
    return document


class VerificationCases:
    def __init__(
        self,
        file: str,
        function: str,
        *,
        tolerances: Mapping[str, Tolerance],
        parsers: Mapping[str, Callable[[str], Enum]],
        result_type: type[NamedTuple] | None = None,
        estimate: Callable[[str], Enum] | None = None,
    ) -> None:
        path = _CASES_DIR / file
        verification = _verification_document(path).get(function)
        rows = verification.get('cases') if isinstance(verification, dict) else None
        if not isinstance(rows, list):
            context = f'{path}: {function}'
            raise VerificationCaseError(context, 'expected a case list')

        self._result_type = result_type
        self._tolerances = tolerances
        self._params = []
        for row in rows:
            inputs = {
                name: parsers.get(name, _number)(value) for name, value in row['inputs'].items()
            }
            expected = {name: _number(value) for name, value in row['expected'].items()}
            values: VerificationCase = (inputs, expected)
            if estimate is not None:
                values = (inputs, expected, estimate(row.get('estimate', 'arithmetic')))
            if not self._params:
                self._first = values
            self._params.append(pytest.param(*values, id=row['id']))

    def params(self) -> list[pytest.ParameterSet]:
        return self._params

    def vector(self, *, use_out: bool) -> tuple[dict[str, Any], Expected, Any]:
        inputs, expected = self._first[:2]
        vector = _vector_inputs(inputs)
        if len(self._first) == 3:
            vector['estimate'] = self._first[2]
        return vector, expected, _allocate_out(self._result_type) if use_out else None

    def assert_result(self, result: object, expected: Expected, *, vector: bool = False) -> None:
        for name, policy in self._tolerances.items():
            value: Any = result if self._result_type is None else getattr(result, name)
            try:
                assert_close(value[0] if vector else value, expected[name], **policy._asdict())
            except AssertionError as error:
                error.add_note(f'field: {name}')
                raise

    def assert_vector_result(self, result: object, expected: Expected, out: object | None) -> None:
        if out is not None:
            if self._result_type is None:
                assert result is out, 'result did not reuse out'
            else:
                for name in self._result_type._fields:
                    assert getattr(result, name) is getattr(out, name), f'{name} did not reuse out'
        self.assert_result(result, expected, vector=True)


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
    return _vector_inputs(inputs), expected, _allocate_out(result_cls)


def _vector_inputs(inputs: Mapping[str, Any]) -> dict[str, Any]:
    return {
        name: (
            EnumArray._from_members(type(value), [value])  # noqa: SLF001
            if isinstance(value, Enum)
            else np.array([value])
        )
        for name, value in inputs.items()
    }


def _allocate_out(result_cls: type[R] | None) -> np.ndarray | R:
    if result_cls is None:
        return np.empty(1, dtype=float)
    return result_cls(*(np.empty(1, dtype=float) for _ in result_cls._fields))


class Tolerance(NamedTuple):
    absolute: float
    relative: float
    quantity: str
    unit: str
    source: str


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
