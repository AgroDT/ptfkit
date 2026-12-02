# EU-PTF v2 parameters

The EU-PTF v2 models are imported from the euptf2 R package (v1.0.0,
commit `f22c38f7e73819ad23d7f6ff00b970288a7d57d0`) and the authors'
[scientific archive](https://doi.org/10.5281/zenodo.3759443) (v2.0.0).
The four VG_PTF26 components come from the scientific archive. The other
77 models come from the package. The package declares GPL-3.
See `specs/models/EUPTF2-LICENSE.txt` for the upstream license.

The compressed `specs/models/euptf2.npz` archive contains 78 arrays keyed by
the lowercase published model names. Each array stores the trained nodes for one model. The first 200
rows per component are its tree roots, with all roots preceding non-root
nodes. Child indices are absolute row indices. A zero left child denotes a
leaf. Columns store the two child indices, split feature index, split
threshold or terminal mean, and terminal response sample. Splits use the
inclusive lower branch. The generator takes predictor order, output
transformations and quantile probabilities from the publication YAML.

To reproduce the archive, pass the package data directory and the scientific
archive's VG_EUHYDI directory to the importer (base R and Info-ZIP).

```sh
Rscript codegen/scripts/import_euptf2.R /path/to/euptf2/data /path/to/suggested_PTFs/VG_EUHYDI specs/models/euptf2.npz
```

## Independent verification

The publication specification includes the upstream predictions and split-boundary
cases in `verification_cases`. Each target runs the same inputs and expected
statistics through the named public methods. The declared absolute and relative
tolerances allow for binary64 rounding in averaging and output transformations.

`mise run models:prepare` also emits test tables and copies the upstream
license into the three distributions. C and C++ share the same test table.
