"""Shared prediction support for quantile regression forests."""

from __future__ import annotations

from numbers import Real
from pathlib import Path, PurePosixPath
from typing import TYPE_CHECKING, Generic, Self, TypeVar, cast

from ptfkit import _models


if TYPE_CHECKING:
    from collections.abc import Sequence
    from enum import IntEnum
    from os import PathLike

    from numpy import floating
    from numpy.typing import ArrayLike, NDArray


def download_weights(repository: str, revision: str, files: tuple[str, ...]) -> Path:
    """Fetch one complete revision into the shared Hugging Face Hub cache."""
    try:
        from huggingface_hub import snapshot_download, try_to_load_from_cache  # noqa: PLC0415
    except ModuleNotFoundError as error:
        if error.name != 'huggingface_hub':
            raise
        message = 'Install ptfkit[hf] to download model weights'
        raise ImportError(message) from error

    # A Rust-populated snapshot has the weights but no Python repository listing.
    first_file = files[0]
    cached_path = try_to_load_from_cache(repository, first_file, revision=revision)
    if isinstance(cached_path, str):
        directory = Path(cached_path).parents[len(PurePosixPath(first_file).parts) - 1]
        if all((directory / file).is_file() for file in files):
            return directory

    directory = Path(
        snapshot_download(repo_id=repository, revision=revision, allow_patterns=list(files))
    )
    for file in files:
        (directory / file).stat()
    return directory


class _Weights:
    """Locate a collection of model weights."""

    _collection: str
    _hf_source: tuple[str, str, tuple[str, ...]] | None = None

    def __init__(self, directory: str | PathLike[str]) -> None:
        self._directory = Path(directory)

    @classmethod
    def from_dir(cls, directory: str | PathLike[str]) -> Self:
        """Use an explicit directory of NumPy arrays."""
        return cls(directory)

    @classmethod
    def download(cls) -> Self:
        """Fetch the collection's pinned Hugging Face revision."""
        if cls._hf_source is None:
            message = 'This collection uses locally supplied weights'
            raise ValueError(message)
        return cls.from_dir(download_weights(*cls._hf_source))


class ForestModel(_Weights):
    """Open forests on demand from a local weights directory."""

    def __init__(self, directory: str | PathLike[str]) -> None:
        super().__init__(directory)
        self._last_model: tuple[str, object] | None = None

    def _predict_fields(
        self,
        name: str,
        inputs: Sequence[ArrayLike],
        size: int,
        out: tuple[NDArray[floating], ...] | None,
    ) -> tuple[float, ...] | tuple[NDArray[floating], ...]:
        """Evaluate default statistics with native broadcasting and optional buffers."""
        last_model = self._last_model
        if last_model is None or last_model[0] != name:
            handle = _models.qrf_from_dir(self._directory, self._collection, name)
            self._last_model = (name, handle)
        else:
            handle = last_model[1]
        if out is None and all(isinstance(value, Real) for value in inputs):
            mean, quantiles = _models.qrf_predict(handle, cast('Sequence[float]', inputs))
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
        _models.qrf_batch(handle, arrays, native_out)
        for target, value in zip(out, native_out, strict=True):
            if target is not value:
                np.copyto(target, value)
        return out


P = TypeVar('P', bound='IntEnum')


class PreparedForest(Generic[P]):
    """A selected forest bound to inputs.

    Do not modify or resize the input arrays while this calculation is in use.
    Prepare a new calculation to change its inputs.
    """

    def __init__(
        self,
        ptf: P,
        handle: object,
        arrays: tuple[NDArray[floating], ...],
    ) -> None:
        self._ptf = ptf
        self._handle = handle
        self._arrays = arrays

    def ptf(self) -> P:
        """Return the exact PTF selected during preparation."""
        return self._ptf

    def _calculate(
        self, size: int, out: tuple[NDArray[floating], ...] | None
    ) -> tuple[float, ...] | tuple[NDArray[floating], ...]:
        if not self._arrays and out is None:
            return _models.qrf_calc_scalar(self._handle)

        import numpy as np  # noqa: PLC0415

        shape = self._arrays[0].shape if self._arrays else ()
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
        if any(np.shares_memory(a, b) for a in self._arrays for b in out):
            message = 'out arrays must not overlap prepared inputs'
            raise ValueError(message)

        native_out = tuple(
            a if a.dtype == np.float64 else np.empty(shape, dtype=np.float64) for a in out
        )
        _models.qrf_calc_batch(self._handle, native_out)
        for target, value in zip(out, native_out, strict=True):
            if target is not value:
                np.copyto(target, value)
        return out


class ForestCollection(_Weights):
    """Prepare a forest calculation using a shared weights cache."""

    def __init__(self, directory: str | PathLike[str]) -> None:
        super().__init__(directory)
        self._source: object | None = None

    def _prepare(
        self,
        target: str,
        variant: P,
        inputs: Sequence[ArrayLike | None],
    ) -> tuple[P, object, tuple[NDArray[floating], ...]]:
        if self._source is None:
            self._source = _models.qrf_source(self._directory, self._collection)

        available = sum(1 << index for index, value in enumerate(inputs) if value is not None)
        choice, indices = _models.qrf_select(self._source, target, variant.value, available)
        selected = tuple(cast('ArrayLike', inputs[index]) for index in indices)
        ptf = type(variant)(choice)
        batch = any(not isinstance(value, Real) for value in selected)
        arrays: tuple[NDArray[floating], ...] = ()
        if batch:
            import numpy as np  # noqa: PLC0415

            arrays = tuple(
                np.broadcast_arrays(*(np.asarray(v, dtype=np.float64) for v in selected))
            )
        handle = _models.qrf_prepare(self._source, target, choice, arrays or selected, batch)
        return ptf, handle, arrays
