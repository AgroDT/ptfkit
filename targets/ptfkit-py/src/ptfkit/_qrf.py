"""Shared prediction support for EU-PTF v2."""

from __future__ import annotations

from numbers import Real
from typing import TYPE_CHECKING, cast

from ptfkit import _models
from ptfkit._models import ModelInputError


if TYPE_CHECKING:
    from collections.abc import Sequence

    from numpy import floating
    from numpy.typing import ArrayLike, NDArray


class ForestModel:
    """Select bundled parameters by scientific model name."""

    def __init__(self, name: str) -> None:
        """Use the bundled forest identified by its published name."""
        self._handle = _models.euptf2_builtin(name)
        self._name = name

    def _predict_fields(
        self,
        name: str,
        inputs: Sequence[ArrayLike],
        size: int,
        out: tuple[NDArray[floating], ...] | None,
    ) -> tuple[float, ...] | tuple[NDArray[floating], ...]:
        """Evaluate default statistics with native broadcasting and optional buffers."""
        if self._name != name:
            message = 'selected model does not match the requested scientific function'
            raise ModelInputError(message)
        if out is None and all(isinstance(value, Real) for value in inputs):
            mean, quantiles = _models.euptf2_predict(self._handle, cast('Sequence[float]', inputs))
            return (*mean, *(value for row in quantiles for value in row))
        import numpy as np  # noqa: PLC0415

        arrays = np.broadcast_arrays(*(np.asarray(value, dtype=np.float64) for value in inputs))
        shape = arrays[0].shape
        if out is None:
            out = tuple(np.empty(shape, dtype=np.float64) for _ in range(size))
        elif len(out) != size or any(
            not isinstance(a, np.ndarray) or a.shape != shape for a in out
        ):
            message = 'out must contain arrays with the broadcast shape'
            raise ValueError(message)
        if any(not np.issubdtype(a.dtype, np.floating) or not a.flags.writeable for a in out):
            message = 'out arrays must be writable floating-point arrays'
            raise ValueError(message)
        if any(np.shares_memory(a, b) for i, a in enumerate(out) for b in out[i + 1 :]):
            message = 'out arrays must not overlap each other'
            raise ValueError(message)
        arrays = [
            a.copy() if any(np.may_share_memory(a, target) for target in out) else a for a in arrays
        ]
        native_out = tuple(
            a if a.dtype == np.float64 else np.empty(shape, dtype=np.float64) for a in out
        )
        _models.euptf2_batch(self._handle, arrays, native_out)
        for target, value in zip(out, native_out, strict=True):
            if target is not value:
                np.copyto(target, value)
        return out
