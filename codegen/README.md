# Code Generator Architecture

`ptfkit-codegen` validates the YAML specifications, compiles their formulas
into a shared semantic representation, and renders every committed target.
The generated files, after their target formatter runs, are the compatibility
contract; internal generator APIs are not.

## Pipeline

1. `specs` validates source and verification files against separate schemas
   and joins them by source slug and function name. It also loads the quantity
   and unit registries.
2. `compile` resolves formulas and output tolerances into `CompiledFunction`
   values and checks verification inputs and expected outputs. The generated
   tests read case data from YAML at runtime.
3. `documentation` provides borrowed source/function facts without target
   markup. `render` contains shared text, Markdown, and C-family expression
   rendering support.
4. `targets::{catalog, reference, native, python, rust}` render concrete
   generated products and return `GeneratedFile` artifacts.
5. `output` owns layouts, formatter execution, cleanup, snapshots, and atomic
   replacement of changed files.

`check-generated` snapshots all marker-owned files, runs the same pipeline,
and fails if the generated tree changes.

## Incremental generation

`generate` hashes input bytes with BLAKE3. A matching snapshot skips loading
YAML, validation, compilation, rendering, and formatting. At build time, `build.rs` embeds
`PTFKIT_CODEGEN_HASH` computed from the build script, generator sources and
templates, Cargo manifest, and lockfile. At runtime, the generator combines
this hash with schemas, quantity and unit registries, formatter versions,
Ruff configuration, and rustfmt and clang-format configuration files in the
workspace along generated output paths.
The database lives in the platform cache directory under `ptfkit/codegen.redb`.
Use `--cache-file <FILE>` with `generate`, `cache info`, or `cache clear` to
select another database. The CLI resolves relative paths from its working directory.

On a snapshot miss, the loader skips publications whose YAML and recorded
dependencies still match. Record new external reads in the loader and include
their directories in `cache::inputs`. Shared definitions, verification cases,
and forest payloads are dependencies of their consumers. QRF publications
form one group because their model IDs and computation tables are shared.

The `sources` table holds dependency hashes, publication metadata for global
checks and indexes, and output references. The `snapshots` table links a
complete input state to source results and shared outputs. Each output records
its raw digest and a reference into `blobs`, which stores final formatted bytes.
On a cache miss, codegen formats temporary files in batches, then stores
their final bytes in redb. Markdown and CMake outputs go directly into the
blob store. After all formatters succeed, codegen commits the snapshot,
applies staged files and cached blobs, and removes obsolete generated files.

Both `generate` and `check-generated` stage files beside their destinations
as `.name.ptfkit-tmp-<random>.ext` so formatters use the original extension
and directory configuration. A formatter failure leaves the checkout's
generated files intact. Each changed file is replaced atomically. Unchanged
files retain their modification times. If interrupted during replacement,
rerun generation to finish synchronizing the checkout.

Removing a publication drops its files from the checkout while older snapshots remain
usable. No absolute checkout paths, parsed YAML, or semantic IR are stored.

Above 512 MiB of unique blob data, generation retains the newest snapshots
that fit within 384 MiB and always keeps the latest one. Unreachable records
are removed for page reuse. These thresholds do not cap physical file size.
`generate` reports specifications rebuilt and files written, including files
restored from the cache. Use `-f json` or `--format json` with `generate`,
`cache info`, `cache clear`, or `corpus-report` for machine-readable output.

`generate --force` bypasses reuse. `validate`, `prepare-models`, and
`check-generated` work independently of the cache.

## Extension points

Add target-local syntax and escaping beside its renderer. Reusable C-family
expression precedence belongs in `render::c`; reusable Markdown file/block
composition belongs in `render::markdown`. Use `render::Writer` only where
indentation-aware text composition is natural. Render Rust as source text with
`///` and `//!` doc comments. Add an `output::Layout` only when a new output group
needs a distinct root, cleanup root, marker, or formatter. Do not introduce a
cross-language syntax AST or let renderers own filesystem, formatting,
or cleanup policy.

## Corpus report

Generate a human-readable summary of the current specification corpus from the
repository root:

```sh
mise run corpus-report
```

Use `--format json` for a deterministic, machine-readable report suitable for
CI checks and publication tables:

```sh
mise run corpus-report --format json
```

The command uses the normal specification loader, schema and semantic
validation, and compilation path. It counts every schema-valid function,
including `draft` and `blocked` functions. Verification coverage counts declared
`cases` and `edge_cases`; it does not describe external predictive
validation on soil datasets, and a declared edge case is not necessarily an
executable test. Provenance counts distinguish published examples from
calculated implementation checks.

The JSON document has stable top-level `sources`, `functions`, `verification`,
`quantity_registry`, `inputs`, `outputs`, `scope`, and `blocked_functions`
sections. Quantity-registry coverage reports used and unused quantity-unit
entries and whether outputs use registry defaults or cited source overrides. Category tables
are emitted as sorted arrays with explicit counts and percentages. Inputs are
resolved by the specification loader and reported separately as `numeric` or
`categorical`.

The schema does not have an explicit publication-year field. The report accepts
the final four characters of the APA-style source slug only when all four are
ASCII digits and lists unresolved source slugs separately. It reports the
existing `prediction_target`, `h_theta`, and `k_h` strings without attempting
free-text scientific-property classification. Blocker evidence is retained from
function documentation and source `scientific_notes`, but the current schema
does not provide structured blocker categories.
