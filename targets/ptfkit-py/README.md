# ptfkit for Python

Python bindings for the pedotransfer functions implemented by ptfkit. Public
functions accept scalar values or NumPy-compatible arrays and delegate the
calculation to native NumPy ufuncs.

## Installation

Supported Python versions are declared in the package metadata.

```shell
pip install ptfkit
```

## Usage

```python
import numpy as np

from ptfkit.jabro1992 import calc_ptf_jabro1992

k_sat = calc_ptf_jabro1992(
    silt=np.array([20.0, 35.0]),
    clay=np.array([30.0, 18.0]),
    bulk_density=np.array([1.3, 1.45]),
)
```

Inputs are keyword-only. Array inputs follow NumPy broadcasting rules, and an
optional `out` array can be supplied for in-place calculation.

## Parsing enum names

Use `from_string()` to parse a member's exact YAML `name`. The match is
case-sensitive and preserves whitespace. An unknown name raises
`ptfkit.enums.EnumParseError`, a subclass of `ValueError`. The message includes
the enum type and the original input.

```python
from ptfkit.soil import UsdaTextureClass
from ptfkit.williams1992 import TextureClass
from ptfkit.zhang_schaap2017 import Estimate

assert UsdaTextureClass.from_string('loamy_sand') is UsdaTextureClass.LOAMY_SAND
assert TextureClass.from_string('class_1') is TextureClass.CLASS_1
assert Estimate.from_string('log10') is Estimate.LOG10
```

The standard Python enum lookups keep their usual meaning. For example,
`TextureClass('1')` looks up the stored value and `TextureClass['CLASS_1']`
looks up the Python member name. Both strings raise `EnumParseError` when passed
to `TextureClass.from_string()`.

## EU-PTF v2

Use `ptfkit.models.Euptf2.from_dir(path)` with a local directory of model files.
To download the pinned collection, install `ptfkit[hf]` and call
`ptfkit.models.Euptf2.download()`. Downloads use the Hugging Face Hub cache.
Set `HF_HUB_OFFLINE=1` to reuse the complete cached collection without network
requests.

Prepare an automatic or explicitly selected PTF for one observation or a
broadcastable batch. Predictor names follow the published models.
Depth is in centimetres and `oc` is an organic carbon mass percentage.

```python
import numpy as np

from ptfkit.models import Awc2, Euptf2, Euptf2Inputs

euptf2 = Euptf2.download()
inputs = Euptf2Inputs(
    ussand=np.array([1.0, 3.4]),
    ussilt=np.array([53.0, 58.1]),
    usclay=np.array([46.0, 38.6]),
    depth_m=np.array([60.0, 20.0]),
    oc=np.array([1.69, 3.16]),
)
prepared = euptf2.prepare_awc2(Awc2.AUTO, inputs)
awc = prepared.calc()
```

The same PTF applies to the whole batch. Use `prepared.ptf()` to retrieve the
chosen variant or pass `Awc2.PTF02` to prepare an explicit variant. An optional
`out` accepts a result record of writable output arrays.

Do not modify or resize the input arrays while the prepared calculation is
in use. Prepare a new calculation to change its inputs.

## Documentation

- [PTF source catalogue](https://agrodt.github.io/ptfkit/ptf-catalog/)
- [Python API](https://agrodt.github.io/ptfkit/reference/python/)
- [Repository](https://github.com/AgroDT/ptfkit)

The applicability of each PTF depends on the dataset, territory, measurement
methods, and variable ranges reported by its source publication. Review the
corresponding source page before using a function outside its calibration
conditions.
