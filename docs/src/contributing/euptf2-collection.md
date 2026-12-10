# EU-PTF v2 parameters

The EU-PTF v2 models are imported from the euptf2 R package (v1.0.0,
commit `f22c38f7e73819ad23d7f6ff00b970288a7d57d0`) and the authors'
[scientific archive](https://doi.org/10.5281/zenodo.3759443) (v2.0.0).
The four VG_PTF26 components come from the scientific archive. The other
77 models come from the package. The package declares GPL-3.
The pinned Hugging Face revision includes the GPL v3 license for the weights.

The [Hugging Face model repository](https://huggingface.co/AgroDT/euptf2)
contains 78 NumPy arrays. The publication specification pins the repository
commit and lists the relative file for each model. Each array stores the trained
nodes for one model. The first 200
rows per component are its tree roots, with all roots preceding non-root
nodes. Child indices are absolute row indices. A zero left child denotes a
leaf. Columns store the two child indices, split feature index, split
threshold or terminal mean, and terminal response sample. Splits use the
inclusive lower branch. The generator takes predictor order, output
transformations and quantile probabilities from the publication YAML.

To reproduce the files, pass the package data directory, the scientific
archive's VG_EUHYDI directory and the output directory to the base R importer.

```sh
Rscript codegen/scripts/import_euptf2.R /path/to/euptf2/data /path/to/suggested_PTFs/VG_EUHYDI /path/to/weights
```

## Recommended models

The specification records the 32 predictor sets and nine target columns used
by `which_PTF()` in the pinned euptf2 package. Predictor set IDs identify
rows in the table. Each cell names the canonical forest recommended for that
target, using the local `KS_PTFnn` spelling for the package's
`log10KS_PTFnn` objects. Every cell contains a recommendation. The table
references 77 forests. Select `VG_PTF26` by its model name to use the forest
from the scientific archive.

The predictor set `PTF25` includes PSD, depth, bulk density, pH in water and
cation exchange capacity. Its `FC` cell recommends `FC_PTF11`, whose
predictors include calcium carbonate. The specification preserves the
published recommendation and the forest's actual input contract.

Sources for the mapping are the [pinned R package table][selection-table] and
[Table 11 in the article][paper-table].

[selection-table]: https://github.com/tkdweber/euptf2/blob/f22c38f7e73819ad23d7f6ff00b970288a7d57d0/donotbuild/table11.csv
[paper-table]: https://gmd.copernicus.org/articles/14/151/2021/#T11

## Independent verification

The publication specification includes the upstream predictions and split-boundary
cases in `verification_cases`. Each target runs the same inputs and expected
statistics through the named public methods. The declared absolute and relative
tolerances allow for binary64 rounding in averaging and output transformations.

`mise run generate` embeds the reference rows directly in the Rust test cases.
`mise run models:prepare` emits the verification tables for the native and
Python tests. C and C++ share the same test table. The SDK installs the license
and attribution beside the weights when `PTFKIT_BUNDLE_EUPTF2_WEIGHTS` is enabled.

To fetch the pinned files for local tests, run the SDK download script from the
repository root and export the same directory for the test runners.

```sh
export PTFKIT_EUPTF2_WEIGHTS_DIR=/path/to/weights
cmake "-DPTFKIT_EUPTF2_WEIGHTS_DIR=$PTFKIT_EUPTF2_WEIGHTS_DIR" \
  -P targets/ptfkit-native/cmake/DownloadEuptf2.cmake
```

`mise run rust:test` runs the Rust verification cases when
`PTFKIT_EUPTF2_WEIGHTS_DIR` is set. Cargo marks the generated cases as ignored
in a default run so they remain visible when weights are unavailable. After
`mise run models:prepare`, run them directly from the repository root with:

```sh
cargo test --manifest-path targets/ptfkit-rs/Cargo.toml --test 'qrf_*' -- --ignored
```

Each model has its own integration test binary. Its cases share the loaded
forest, and the process releases it on exit. To run one model, replace
`'qrf_*'` with its test target, such as `qrf_awc_2_ptf01`. To select one
case, pass its name before `-- --ignored`, for example
`calc_ptf_szabo2021_awc_2_ptf01::case_01_yaml_original_sample_1`.
