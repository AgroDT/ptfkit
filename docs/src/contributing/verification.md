---
title: Scientific verification policy
---

# Scientific verification policy

Verification cases fix representative inputs and expected outputs in each PTF
specification. They test generated implementations; they do not replace model
evaluation against observations.

## Provenance

Only two provenance kinds are supported:

- `published` means the complete input-output pair appears in the publication,
  supplementary material, official author software, or another authoritative
  source. `source_location` records where it can be checked.
- `calculated` means no complete numerical example was published. A reviewer
  selected a physically meaningful input and calculated the expected output
  from the published computational contract. `rationale` explains that choice.
  `source_location` may additionally identify a published input row or other
  provenance used to select the calculated case.

Both kinds require `inputs` and `expected`. Record-valued functions require
every output field. Case IDs must be unique within each function and valid as
Rust test function names. Use descriptive lowercase `snake_case` identifiers and
avoid Rust keywords. Specification validation checks uniqueness but does not
validate Rust identifier syntax. Invalid names can cause Rust code generation
or subsequent compilation to fail.

A calculated case is implementation verification, not independent validation
of the PTF's scientific accuracy and not evidence of parity with an unpublished
artifact.

```yaml
verification_cases:
  - id: representative_soil
    kind: calculated
    inputs:
      clay: 30.0
      silt: 20.0
      soil_organic_carbon: 1.0
    expected:
      field_capacity: 0.213
      permanent_wilting_point: 0.117
    rationale: >-
      Interior physically plausible mineral-soil composition using mass
      percentages for texture and soil organic carbon.
```

A published lookup row instead records its source:

```yaml
verification_cases:
  - id: published_table_case
    kind: published
    inputs: {soil_texture: sand}
    expected: {coefficient: 1.25}
    source_location: "Table 4, row 2"
    notes: Values transcribed from the primary source.
```

The absence of a published example, row-level dataset, supplement, or author
calculator does not block extraction or implementation when the formula,
coefficients, units, preprocessing, transforms, branches, applicability, and
other parts of the computational contract are complete. Missing or ambiguous
parts of that contract remain blockers. Rights and licensing are a separate
release gate.

## External case files

For a function in `specs/functions/<slug>.yaml`, omit the
function's `verification_cases` field to load its entry from
`specs/verification/<slug>.yaml`. Use the function's exact specification
`name` as the key. Each entry contains a `cases` list and may also contain
`tolerances` for individual outputs.

For example, `specs/verification/jabro1992.yaml` includes this case.

```yaml
calc_ptf_jabro1992:
  cases:
    - id: loam
      kind: calculated
      inputs: {silt: 38.72, clay: 11.05, bulk_density: 1.42}
      expected: {k_sat: 9.804037952717678e-06}
      rationale: Calculated from equation (3) and unit conversion.
```

QRF functions require external cases. Move any `verification_tolerances`
to the same function's `tolerances` mapping. Other functions in the same
publication can use inline cases. An explicit inline list takes precedence
for those functions, even when empty. Define anchors and aliases in the same
YAML document. See `specs/verification/clapp1978.yaml` for an enum input
and a record result.

A missing file or function entry supplies no cases. This is allowed for
`draft` and `blocked` functions. Both `ready-for-implementation` and
`implemented` require at least one case.

`mise run validate` and `mise run generate` apply the same checks to both
formats. Run generation after editing verification data. Tests read external
inputs and expected values at runtime, so edits to these values work with
existing test binaries. Changes to tolerances require regeneration and
rebuilding compiled tests.

Rust runs external YAML cases through one integration test target. It reads
case IDs from YAML at runtime. Pass a substring filter or use `--exact` with the
full case name. Use `--list` to print the case names.

```sh
cargo test --manifest-path targets/ptfkit-rs/Cargo.toml --test verification -- clapp1978
cargo test --manifest-path targets/ptfkit-rs/Cargo.toml --test verification -- --list
```

CTest registers one test per native executable. For external YAML cases, the
C and C++ runner reports each case by name and continues after comparison
failures. A case counts as failed once even if several outputs differ. The
executable returns a nonzero status if any case fails.

To isolate a failure, [run the native executable](development.md#test-infrastructure)
with the function name and case ID.

During collection, pytest loads the inputs and expected values for every
case in each selected module. The YAML case ID identifies the scalar test.
For each function with external cases, pytest also runs the first case with
one-element arrays. The `vector[array]` test passes `out=None`, and
`vector[out]` checks that the function returns each supplied output buffer
by identity. Both modes check the values against the same expected outputs.

From `targets/ptfkit-py`, list the tests for one source or run a single case
by its full node ID.

```sh
uv run pytest --no-cov --collect-only -q tests/test_jabro1992.py
uv run pytest --no-cov 'tests/test_jabro1992.py::test_calc_ptf_jabro1992_verification[loam]'
uv run pytest --no-cov 'tests/test_jabro1992.py::test_calc_ptf_jabro1992_vector[out]'
```

## Numerical comparison

Every scalar output and record field declares a stable physical or model
`quantity`. The repository-level `specs/quantities.yaml` registry assigns a
reviewed project-default tolerance to each normalized quantity-unit combination.
`specs/units.yaml` owns equivalent notations only; output `reported_unit` preserves
the source spelling. Aliases never convert numerical values, and tolerances remain
specific to the quantity × unit pair.
An unknown quantity or unit is a validation error; there is no global
scientific fallback and no implicit unit conversion.

A publication may support a more appropriate tolerance for an output.
For external cases, declare the override in the function's `tolerances`
mapping alongside `cases`. For inline cases, use `verification_tolerances`
on the function as shown below. Both mappings use the same output names
and require a citation for each override.

```yaml
verification_tolerances:
  field_capacity:
    absolute: 0.005
    relative: 0.01
    source_location: "Table 5"
```

The cited override replaces the registry default. Model-performance metrics
such as RMSE, MAE, bias, or R² must not be converted mechanically into
implementation tolerances.

For external cases, codegen resolves each output's tolerance and generates
named constants in the Rust and Python test suites and a shared C/C++ header.
Each constant carries the absolute and relative limits, quantity, unit, and
source. The test helpers use the expected value of each case to compute the
final tolerance.

All Rust, Python, C, and C++ generated tests resolve the same comparison:

```text
scientific_tolerance = max(absolute, relative * abs(expected))
abs(actual - expected) <= max(scientific_tolerance, floating_point_guard)
```

`absolute` is mandatory and expressed in the output unit; `relative` is
optional and dimensionless. The floating-point guard in each target's handwritten test helper only
absorbs insignificant implementation and math-library variation and is much
smaller than normal scientific tolerances. Failure messages report actual and
expected values, their difference, and the resolved tolerance. Rust reports
the case in the test name and the compared expressions in the assertion.
External verification tests also report the quantity, unit, and tolerance
source, including the citation for a source override.
Specification compilation rejects any case whose resolved scientific tolerance
is greater than or equal to the magnitude of a non-zero expected value, because
such a comparison would accept zero.

Registry values are transparent ptfkit verification policy. They are not
universal metrological claims, measurement uncertainty, or evidence of PTF
predictive accuracy. Stored expected values may retain extra digits for stable
regeneration without implying that every digit is scientifically significant.

## Selecting calculated cases

Prefer a complete published predictor row without an output, then published
means or medians, then an interior point of the documented domain, and finally
an expert-selected typical soil. Inputs must use the stated units and scales,
stay away from boundaries, keep texture components and logarithm arguments
valid, and respect physical relations such as
`theta_1500 <= theta_33 <= theta_s`.

Piecewise functions, decision trees, and other multi-branch models need at
least one case for every material computational branch. Use published cases
where they exist and calculated cases for the remaining branches. Expected
calculated outputs are produced once with simple reference code and retained in
YAML; generation does not recalculate them.
