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

All targets read upstream predictions and split-boundary cases from
`specs/verification/szabo_weynants_weber2021.yaml` at test time. Each target
runs the same inputs through its public API and compares the resulting
statistics with the expected values. The absolute and relative tolerances
allow for binary64 rounding in averaging and output transformations.
Changes to the tolerances require regeneration and a rebuild.

The SDK installs the license and attribution beside the weights when
`PTFKIT_BUNDLE_EUPTF2_WEIGHTS` is enabled.

The `rust:test`, `python:test`, and `native:test` Mise tasks depend on
`models:fetch-test-weights` and set `PTFKIT_EUPTF2_WEIGHTS_DIR` to
`.cache/test-weights/szabo_weynants_weber2021/` by default. The download task
recreates that cache if its `.revision` stamp is missing or differs from the
pinned revision. It records the revision before downloading, so a retry
after an interruption fetches only the missing files.
A populated cache can be used offline.

Set `PTFKIT_EUPTF2_WEIGHTS_DIR` or `PTFKIT_TEST_WEIGHTS_szabo_weynants_weber2021`
before running Mise to use your own directory and skip the download.

Use the QRF download script with the collection's generated manifest to
populate a directory for direct test commands and SDK packaging:

```sh
export PTFKIT_EUPTF2_WEIGHTS_DIR=/path/to/weights
cmake \
  "-DPTFKIT_QRF_MANIFEST=$PWD/targets/ptfkit-native/cmake/qrf_szabo_weynants_weber2021.cmake" \
  "-DPTFKIT_QRF_DESTINATION=$PTFKIT_EUPTF2_WEIGHTS_DIR" \
  -P targets/ptfkit-native/cmake/DownloadQrfWeights.cmake
```

`mise run rust:test` includes the QRF verification cases. The Rust runner marks
them as ignored in a default run so they remain visible when weights are
unavailable. With `PTFKIT_EUPTF2_WEIGHTS_DIR` set and the arrays prepared by
`mise run models:prepare`, run them directly from the repository root with:

```sh
cargo test --manifest-path targets/ptfkit-rs/Cargo.toml --test verification -- --ignored calc_ptf_szabo2021_
```

The shared verification test binary filters named cases before accessing their
weights. It runs each selected forest's cases together and releases the fixture
before starting the next forest. Use a function name to select one model, or
pass a full case name with `--exact`. List available cases without loading any
weights with `cargo test --test verification -- --ignored --list` in the Rust crate.
