# Development guide

ptfkit is specification-driven. YAML files describe source publications and
function contracts; the code generator validates those files and writes the
language targets, tests, and PTF catalog. Generated files are committed so that
published package builds do not depend on running codegen. Large prepared model
arrays are the exception: they are ignored in Git and included in release packages.

## Repository layout

- `specs/functions/` contains one YAML specification per source publication.
- `specs/definitions/` contains reusable definitions referenced by source
  specifications through relative local file references.
- `specs/schema/` defines the specification format.
- `codegen/` contains validation and generation code.
- `targets/ptfkit-native/` contains the C11 headers and C++23 modules.
- `targets/ptfkit-py/` contains the Python package and its native extension.
- `targets/ptfkit-rs/` contains the Rust crate.
- `docs/mkdocs.yml` configures the documentation site.
- `docs/src/` contains published Markdown, navigation, and static assets
  including generated files.
- `.agents/skills/` contains the assisted extraction, generation, and review
  workflows.

For the specification format and its cross-target contracts, see
the [PTF source specification guide](../ptf-catalog/index.md).

## Toolchains and dependencies

Install [Mise](https://mise.jdx.dev/getting-started/) and activate it in your
shell. `mise.toml` is the source of truth for the pinned Rust, uv, CMake,
Ninja, Clang, Ruff, ty, and prek toolchains; `mise.lock` records their resolved
downloads and checksums. The native target requires the C11/C++23 compiler
provided by Clang.

The pinned `clangxx` Conda environment supplies both C and C++ compilers.
The matching `clang_tools` environment provides `clang-scan-deps` and
`clang-format`. The native CI job builds and tests both the source tree
and a C++ client of the installed SDK on all three platforms.

- Linux uses `clang` and `clang++` with a shared sysroot. The build RPATH
  prioritizes the toolchain runtime over libraries from host directories.
- macOS uses the same compiler drivers with the macOS SDK from Xcode or
  the Command Line Tools.
- Windows uses `clang-cl` for both languages. Install Visual Studio Build
  Tools with the C++ workload and a Windows SDK. The native tasks locate
  Visual Studio with `vswhere` and initialize the x64 build environment.

From the repository root, trust the repository configuration and install the
pinned toolchains:

```sh
mise trust
mise install
```

Install the Git hook shim once the `prek` toolchain is available:

```sh
prek install
```

Use `cargo` to manage dependencies for the codegen and Rust target, and use `uv`
to manage the Python environment. Add, update, or remove dependencies through
these tools instead of manually editing dependency lists in `pyproject.toml` or
`Cargo.toml`.

Prepare the Python environment with:

```sh
mise run python:sync
```

List the available project tasks with `mise tasks ls`, inspect one with
`mise tasks info <task>`, and run one with `mise run <task>`. For example:

```sh
mise tasks ls
mise run python:test
```

To update a toolchain, change its exact version in `mise.toml`, regenerate the
corresponding lock entry with `mise lock <tool>`, and install it locally with
`mise install <tool>`. Commit both `mise.toml` and `mise.lock`; do not edit the
lockfile by hand. Use `mise lock` without a tool name to refresh every existing
lock entry.

## Specifications and generated targets

The [PTF source specification guide](../ptf-catalog/index.md) explains the
scientific information represented by each YAML file. The JSON Schema and
`mise run validate` define the complete structural and semantic contract.
Verification-case provenance and the shared cross-target comparison policy are
documented in the [scientific verification policy](verification.md). Calculated
expected values are fixed in YAML and are not regenerated from semantic IR.

Do not edit generated target sources, tests, the PTF catalog, or generated API
reference pages directly. Regenerate every target and the PTF catalog with:

```sh
mise run generate
```

Generation reuses formatted files from a local cache shared by all checkouts.
Cache hits restore missing or edited generated files and preserve unchanged files.
Generation and drift checks format temporary files beside their destinations.
Only files whose final contents differ are replaced. A formatter failure
leaves existing generated files intact.
Use `mise run generate --force` to rebuild everything and refresh the cache.
The cache survives `mise run clean` and removal of Cargo build directories.

```sh
mise run codegen:cache info
mise run codegen:cache clear
```

The info command prints the path even when the file does not exist. By default,
the clear command deletes the database shared by all local checkouts, including
older snapshots. Use it if the database is corrupt or its format has changed.

To isolate a run, pass the same file to each command. Relative paths in these
Mise tasks start at the repository root.

```sh
mise run generate --cache-file codegen/target/test.redb
mise run codegen:cache info --cache-file codegen/target/test.redb
mise run codegen:cache clear --cache-file codegen/target/test.redb
```

When changing the generator, specification schema, output formatting, or
generation infrastructure, verify deterministic regeneration across every
codegen-owned target family with:

```sh
mise run generate-check
```

The command bypasses the cache, regenerates all targets, and reports
added, removed, or modified generated files.

### Preparing model builds and tests

Rosetta3 uses a NumPy array under `specs/models/`. The publication YAML defines
each calculation and its verification cases.

```sh
mise run models:prepare
```

The target build and test tasks run preparation automatically. Run it explicitly
before direct Cargo, Python or CMake builds in a checkout. Preparation writes
the bundled model arrays into the target directories.
`generate-check` verifies the committed APIs and test harnesses.

Release CI runs preparation before packaging. The crate, sdist and native SDK
include the bundled Rosetta3 data needed to build independently.
Codegen's neural verification example requires both Rust and C compilers.
Set `PTFKIT_EUPTF2_WEIGHTS_DIR` to a directory of pinned EU-PTF v2 weights for
the cross-target scientific tests. See [EU-PTF v2 parameters](euptf2-collection.md).

Each QRF publication defines one collection identified by its source slug.
Set `qrf_model.file` to the relative NPY path for each model and add
`qrf_weights` when the collection has a pinned Hugging Face revision.
List accompanying files such as a license in `qrf_weights.extra_file` using
paths relative to the same repository revision. Codegen includes them in the
CMake download manifest alongside the model files.
If `qrf_selection.api_name` is set, it names the generated native collection API.
Generation works with the specification alone. Target test adapters resolve
the weights directory for the publication being verified.

For a QRF collection with a published recommendation table, declare
`qrf_selection.required_predictors` and the distinct predictor sets in
`qrf_selection.sets`. Each set names its remaining predictors and maps every
target to a model declared in the same source. Set `qrf_model.target` on each
of these models. The recommendation table and the predictors accepted by each
forest are independent source data.

### Generation conventions

Name each source in `specs/functions/` and its matching file in
`specs/verification/` after the first author's surname and publication year.
Use lowercase ASCII letters, omit spaces and punctuation, and fold diacritics
(e.g. `Ferrer Julià` becomes `ferrerjulia2004.yaml` for the 2004 paper).
Codegen checks the filename stem against `^[a-z]+[0-9]{4}$`. Verify the author
and year against the citation during review. Codegen uses the source slug
for Rust, Python, and C++ modules, C headers, tests, and documentation. Generated
function names follow `calc_ptf_<first-author><year>[_<extra>]` where applicable.

The Rust crate root, `targets/ptfkit-rs/src/lib.rs`, is generated together with
the source and shared-definition modules. It declares every generated module
automatically; no manual registration is needed when adding specifications.
Crate documentation, `VERSION`, and the test-only `test_support` declaration are
maintained in the Rust generator.

Each source has one public Python module, `ptfkit.<apa_article_key>`. Codegen
creates it by default. Set `generation.public_python: manual` only when the
public wrapper must be maintained manually; the wrapper must still delegate to
the generated native ufuncs rather than duplicate formulas.

Codegen compiles each `implementation` into a shared semantic model and renders
the Rust, C, C++, and native NumPy implementations independently. Documentation
is generated from the same validated specification. Put target-independent
summaries, parameter descriptions, return descriptions, notes, and warnings in
the YAML rather than adding them to generated files.

### Test infrastructure

Codegen reads verification cases and output tolerance overrides from
`specs/verification/<slug>.yaml` for every calculation backend.
See [external case files](verification.md#external-case-files) for the format
and rules for missing cases. Shared test
helpers and their comparator tests are maintained by hand in each target:

- Rust: `targets/ptfkit-rs/src/test_support.rs` for unit tests and
  `targets/ptfkit-rs/tests/verification/main.rs` for external YAML cases.
- Python: `targets/ptfkit-py/tests/_helpers.py` and `tests/test_comparator.py`.
- C and C++: `targets/ptfkit-native/tests/support/close_enough.h` and
  `tests/support/comparator.c` (compiled as C11 and C++23).

With `BUILD_TESTING=ON`, CMake looks for the libyaml headers and library
(`libyaml-dev` on Ubuntu). If either is missing, CMake fetches libyaml 0.2.5,
verifies the archive checksum, and builds it statically for the native tests.
For offline builds without a system installation, set the CMake variable
`FETCHCONTENT_SOURCE_DIR_LIBYAML` to an unpacked libyaml source directory.
The installed SDK has no libyaml dependency.

A native test executable accepts the function name and case ID to run a
single external case.

```sh
targets/ptfkit-native/build/tests/c/c_clapp1978 calc_ptf_clapp1978 table_2_sand
```

Python source distributions include the YAML fixtures. When preparing a Rust
source package, run `mise run rust:prepare-package-cases` from the checkout
before `cargo package`. Both packages use `tests/verification/data/` for fixtures.

Native comparator rejection cases use names such as `reject relative` and
`reject nan`. `tests/support/check_rejection.cmake` requires exit code 1 and an
assertion diagnostic naming the requested case; unrelated failures do not pass.

These files have no generated-file marker and are not codegen outputs. Edit them
directly when changing test infrastructure, then run the target verification
suites. Keep the shared comparison policy consistent across targets.

The handwritten native tests `tests/support/umbrella.c` and
`tests/support/umbrella.cpp` check function and result-type access through
`<ptfkit/ptfkit.h>` and `import ptfkit`, respectively. The C test is compiled as
both C11 and C++23 and checks that all public headers can be included together.
Generated verification tests use individual source headers or modules without
repeating the suite through the umbrella.

### Codegen rendering expectations

Use `snapbox::assert_data_eq!` for rendered output in codegen tests. Keep short
blocks (roughly eight lines or fewer) inline with `snapbox::str!`, using explicit
`\n` escapes; store longer outputs under `codegen/src/fixtures/expected/` and use
`snapbox::file!`. Apply this guideline to each expectation rather than grouping
short outputs into files just because other tests in the module use files.
External paths are relative to the Rust source file containing the assertion.

`snapbox::str!` removes one leading and one trailing newline from multiline
values, including literals with `\n` escapes. For example, use
`snapbox::str!["first\nsecond\n\n"]` to expect `first\nsecond\n`.

Use `.raw()` only when default filters would weaken the intended assertion, such
as a test of literal Markdown backslash escapes. Otherwise keep the default
comparison. Wildcards such as `[..]` and a standalone `...` are meaningful in
expected text; use them only for intentionally variable content. Text comparisons
normalize line endings even with `.raw()`, but preserve trailing spaces and the
presence of a final newline.

Expected files are reviewed test fixtures, even when their contents include a
generated-file header. They are not outputs of `mise run generate`. Use small,
controlled inputs rather than snapshots of the live publication corpus. Keep
short scalar/expression assertions and structural checks explicit.

After an intentional output change, update only the relevant tests, for example:

```sh
mise run codegen:test-update \
  declares_every_native_ufunc_in_sorted_order
```

The task sets `SNAPSHOTS=overwrite`. Pass multiple test name filters separated by
spaces to update matching tests in one run, or omit arguments to update all
codegen snapshots:

```sh
mise run codegen:test-update \
  serializes_coverage_and_orders_text_sections writes_display_values_and_blank_lines
mise run codegen:test-update
```

Review every changed expectation against the intended contract. Updates overwrite
inline expectations and external files directly. Keep `SNAPSHOTS` unset in
normal runs and CI, then run `mise run codegen:verify` without it. Do not trim
rendered output to make expectations match: whitespace and final newlines are
part of these comparisons. `mise run generate-check` remains the separate check
for repository-wide generated-output drift.

### Adding a PTF

The assisted workflow uses the skills in `.agents/skills/`:

1. Give `ptf-extract` a readable local source paper. It writes a blocked or
   review-ready draft under `specs/functions/` using only information supported
   by that source.
2. Review the YAML and resolve every blocker, including missing metadata.
3. Run `ptf-generate <apa_article_key>` to validate, generate, run the complete
   verification suite, and mark the reviewed source implemented.
4. Optionally run `ptf-review <apa_article_key>` for an independent, read-only
   pre-merge review.

The source paper is transient input. The reviewed specification is the
persisted record and the source of truth for generated implementations.

## Corpus reporting

The code generator can summarize the current validated specification corpus in
the terminal:

```sh
mise run corpus-report
```

Generate deterministic JSON for CI or publication-oriented tables with:

```sh
mise run corpus-report --format json
```

All counts are derived from `specs/functions/` through the normal loader,
validation, and compilation pipeline. The report intentionally includes
schema-valid `blocked` functions. Its verification coverage describes declared
verification cases and edge cases in the specifications; it is neither predictive
benchmarking nor external validation against soil datasets, and descriptive
edge cases are not claimed to be executable tests.

Publication years are derived only from a four-digit suffix on the APA-style
source slug because the current schema has no explicit year field. Unresolved
slugs are reported rather than guessed. Prediction targets and hydraulic model
descriptions are reported exactly as structured in the schema; the command does
not infer scientific-property groups from free text. The JSON document uses
stable `sources`, `functions`, `verification`, `inputs`, `outputs`, `scope`, and
`blocked_functions` sections with explicit counts.

## Checks

Use the smallest relevant checks while iterating. Before submitting changes that
affect multiple targets, run the complete target verification suite:

```sh
mise run verify
```

For a narrower change, run the component verification suite:

```sh
mise run codegen:verify
mise run rust:verify
mise run native:verify
mise run python:verify
```

Each component `verify` runs all of its format, lint, type-checking, and test
checks. `mise run test` runs only the target test suites together. Python tests
build the local native extension before exercising the public API.

### Codegen errors

Represent codegen-owned failures with typed errors derived using `thiserror`.
Keep error variants and message formatting with the owning module, and preserve
their data when passing errors between layers. `diagnostics::ValidationReport`
collects independent diagnostics; its entries are not a chain of causes.
Reserve `anyhow` for command orchestration and infrastructure context. Custom
Serde deserialization converts domain errors through `serde::de::Error::custom`
at that API boundary. Error tests should assert variants, fields, locations,
and accumulation behavior rather than message wording or formatting.

Use methods on error types to assemble context and prepare owned error data.
Simple enum variants can be constructed directly. When chaining a context
method onto a variant with named fields, provide a thin constructor, such as
`ValidationKind::duplicate_case(id).in_function(document, function, path)`,
instead of calling the method directly after a struct-style enum literal.

## Documentation

Build or serve the site through the locked MkDocs environment:

```sh
mise run docs:build
mise run docs:serve
```

Run `mise run generate` before building documentation if specifications or codegen
changed.

The MkDocs configuration is `docs/mkdocs.yml`; it renders `docs/src/` into
`docs/dist/`. Handwritten pages are maintained under `docs/src/`. The PTF
catalog and API reference pages are generated from reviewed specifications and
the compiled semantic model. The catalog has separate `sources/` and
`definitions/` pages; the latter include every validated shared-definition
YAML, even when no function uses it. C reference Markdown is generated under
`docs/src/reference/c/`; C++ reference Markdown is generated under
`docs/src/reference/cpp/`; Python module pages are generated under
`docs/src/reference/python/` and render public docstrings through
`mkdocstrings`. Used shared definitions receive domain-module reference pages;
source pages link to shared types and keep source-local types. Rust API
documentation includes definition and member descriptions from YAML and is
published by [docs.rs](https://docs.rs/ptfkit/).

## Change scope and commits

Follow [Adding a PTF](#adding-a-ptf) for new functions. Keep the extraction,
review, generation, and other changes for one source publication in a single
commit. Keep formula changes limited to one function or a closely related
group, and do not combine them with an unrelated refactor.

Use English Conventional Commits:

```text
<type>(<scope>): <short summary>

[optional body]

[optional footer(s)]
```

Use imperative mood, keep the subject to 50 characters or fewer, and avoid
emojis. If a body is needed, wrap it at 72 characters.
