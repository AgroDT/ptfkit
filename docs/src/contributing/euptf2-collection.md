# EU-PTF v2 parameters

The EU-PTF v2 models are imported from the euptf2 R package (v1.0.0,
commit `f22c38f7e73819ad23d7f6ff00b970288a7d57d0`) and the authors'
[scientific archive](https://doi.org/10.5281/zenodo.3759443) (v2.0.0).
The four VG_PTF26 components come from the scientific archive. The other
77 models come from the package. The package declares GPL-3.
See `specs/models/EUPTF2-LICENSE.txt` for the upstream license.

Each NumPy array stores the trained nodes for one model. The first 200
rows per component are its tree roots, with all roots preceding non-root
nodes. Child indices are absolute row indices. A zero left child denotes a
leaf. Columns store the two child indices, split feature index, split
threshold or terminal mean, and terminal response sample. Splits use the
inclusive lower branch. The generator takes predictor order, output
transformations and quantile probabilities from the publication YAML.

Run the importer once when updating the source parameters. Pass a model
from the R package, or the four archive files in specification order for
VG_PTF26. The importer requires only base R.

```sh
Rscript codegen/scripts/import_euptf2.R specs/models/ths_ptf01.npy /path/to/data/THS_PTF01.rdata
```

## Independent verification

The publication specification includes the upstream predictions and split-boundary
cases in `verification_cases`. Each target runs the same inputs and expected
statistics through the named public methods. The declared absolute and relative
tolerances allow for binary64 rounding in averaging and output transformations.
