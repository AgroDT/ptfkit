use std::fmt::Write as _;

use super::selection::Plan;

pub(super) fn render(
    slug: &str,
    plan: &Plan<'_>,
    results: &str,
    source: &str,
    has_weights: bool,
) -> String {
    let mut python = String::from(
        "\"\"\"Prepared quantile regression forest calculations.\"\"\"\n\
         from __future__ import annotations\n\n\
         from dataclasses import dataclass\n\
         from enum import IntEnum\n\
         from typing import TYPE_CHECKING, Generic, NamedTuple, TypeVar, cast, overload\n\n\
         from ptfkit._qrf import ForestCollection, PreparedForest\n\n\n\
         if TYPE_CHECKING:\n    from numpy import floating\n    from numpy.typing import ArrayLike, NDArray\n\n\
         T_co = TypeVar('T_co', covariant=True)\n\n",
    );
    python.push_str(results);
    python.push_str(source);
    python.push_str(
        "\n\n@dataclass(frozen=True, slots=True)\n\
         class QrfInputs:\n    \"\"\"Predictor measurements as scalars or broadcastable arrays.\"\"\"\n",
    );
    for (index, predictor) in plan.predictors.iter().enumerate() {
        let optional = if index < plan.required_count {
            ""
        } else {
            " | None = None"
        };
        writeln!(python, "    {predictor}: ArrayLike{optional}").unwrap();
    }
    for target in &plan.targets {
        let name = &target.type_name;
        let result = target.result_type;
        writeln!(
            python,
            "\n\nclass {name}(IntEnum):\n    \"\"\"PTF variants for {property}.\"\"\"\n\n    AUTO = 0",
            property = target.name
        )
        .unwrap();
        for (index, variant) in target.variants.iter().enumerate() {
            writeln!(
                python,
                "    {} = {}",
                variant.name.to_ascii_uppercase(),
                index + 1
            )
            .unwrap();
        }

        writeln!(
            python,
            r#"

class Prepared{name}(PreparedForest[{name}]):
    """A prepared {property} calculation."""

    @overload
    def calc(self, *, out: None = None) -> {result}[float] | {result}[NDArray[floating]]: ...

    @overload
    def calc(self, *, out: {result}[NDArray[floating]]) -> {result}[NDArray[floating]]: ...

    def calc(
        self, *, out: {result}[NDArray[floating]] | None = None
    ) -> {result}[float] | {result}[NDArray[floating]]:
        """Evaluate the prepared inputs with optional NumPy output buffers."""
        if out is not None and not isinstance(out, {result}):
            message = 'out must be a {result} of arrays'
            raise ValueError(message)
        values = self._calculate(len({result}._fields), out)
        return out if out is not None else cast('{result}[float] | {result}[NDArray[floating]]', {result}(*values))
"#,
            property = target.name
        )
        .unwrap();
    }

    writeln!(
        python,
        "\n\nclass QrfCollection(ForestCollection):\n    \"\"\"Prepare predictions from this weights collection.\"\"\"\n\n    _collection = {slug:?}"
    )
    .unwrap();
    if has_weights {
        python.push_str("    _hf_source = (HF_REPOSITORY, HF_REVISION, WEIGHT_FILES)\n");
    }
    let inputs = plan
        .predictors
        .iter()
        .map(|name| format!("inputs.{name}"))
        .collect::<Vec<_>>()
        .join(", ");
    for target in &plan.targets {
        let method = &target.method;
        let name = &target.type_name;
        writeln!(
            python,
            r#"
    def prepare_{method}(self, ptf: {name}, inputs: QrfInputs) -> Prepared{name}:
        """Bind one PTF to a scalar observation or broadcast batch.

        Do not modify or resize the input arrays while the prepared calculation
        is in use. Prepare a new calculation to change its inputs.
        """
        if not isinstance(ptf, {name}):
            message = 'expected a {name} PTF selector'
            raise TypeError(message)
        return Prepared{name}(*self._prepare({target:?}, ptf, ({inputs},)))
"#,
            target = target.name
        )
        .unwrap();
    }
    python
}
