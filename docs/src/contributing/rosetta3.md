---
title: Rosetta3 parameters
---

# Rosetta3 parameters

The bundled `specs/models/rosetta3.npy` contains parameters imported
from [USDA rosetta-soil](https://github.com/usda-ars-ussl/rosetta-soil), version
`0.3.3.dev2+g6b0e3902f`, commit `6b0e3902f8a145805d41b691dc36f8e69e898f2a`.
Retrieval recorded with the initial bundle: 2026-10-30. Upstream license:
CC0-1.0. Upstream attributes the trained parameters to Marcel Schaap and
Yonggen Zhang. The imported binary is redistributed under that upstream notice.

Model preparation reads both Rosetta3 and EU-PTF v2. If the checkout contains Git LFS pointers, run
`git lfs pull --include="specs/models/*.npy,specs/models/*.npz"` before preparing model data.

The YAML specification declares the artifact path, license,
network dimensions, parameter ordering, scales, and scientific calculations.
`codegen/scripts/import_rosetta3.py` writes one float64 NumPy array from a trusted
local upstream checkout, in network, member, and layer order. Each layer stores
its row-major weights followed by its biases.
The NPZ metadata uses pickle; run the importer only on a trusted checkout.

Use `mise run generate` and `mise run models:prepare`, followed by
`mise run verify`. Explicit model initialization shares immutable bundled
weights. Each function’s `verification_cases` in
`specs/functions/zhang_schaap2017.yaml` records upstream predictions and their
estimate mode for the Rust, C, C++, and Python tests.
