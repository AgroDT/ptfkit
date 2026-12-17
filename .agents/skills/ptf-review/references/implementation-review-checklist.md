# Implementation review checklist

## Specification and IR

- [ ] YAML validates against the active unversioned schema and semantic checks.
- [ ] Every record `outputs.name` is PascalCase and names generated structures
  and classes; `$defs` keys only resolve local references.
- [ ] Every public function name, argument, output, unit, and IR expression
  matches the YAML specification.
- [ ] Every categorical argument binds its function-local name to the intended
  enum type; type and optional binding descriptions retain their separate roles.
- [ ] Enum member names, exact canonical textual values, order, and optional
  descriptions match the source-supported specification. Verification inputs use
  member names, never textual values or generated ordinals.
- [ ] Every lookup maps the declared enum to the declared record, covers each
  member exactly once, and gives each row exactly the record fields. Lookup
  invocation keys have the declared enum type, and record-field access resolves
  to real fields.
- [ ] No scientific assumption is present only in generated code.

## Formula and units

- [ ] Formula terms, constants, unit conversions, output order, and numeric
  policy match the YAML specification.

## Retained targets

- [ ] Generated Rust, C, and C++ preserve enum types, member identity, typed
  lookup conversion, record shape, and numeric computation from the semantic IR.
- [ ] Generated native NumPy ufuncs use the same IR and private ordinal encoding
  only as a target implementation detail.
- [ ] Generated target tests cover every inline and external verification case.
      Check inputs, all expected fields, provenance, and per-function ID
      uniqueness against the same rules in `docs/src/contributing/verification.md`.
- [ ] The matching `specs/verification/<apa_article_key>.yaml` is tracked or
      included in the change when used. Check each group by specification
      function `name`, including `cases` and optional `tolerances`. Inline
      lists take precedence even when empty. QRF cases remain inline.
- [ ] Every `ready-for-implementation` or `implemented` function has at least
      one case. A missing file or group supplies no cases.
- [ ] For external lists, compare YAML case IDs with Rust `verification` test
      names, C and C++ runner output, and pytest parameter IDs. Check the
      function and file binding in each target. CTest counts executables, so
      its summary alone cannot establish case coverage.
- [ ] Valid IR unsupported by a retained target is reported as a generator
  capability blocker, not replaced with hand-written computation.

## Python API

- [ ] Public module and function names, keyword-only inputs, scalar/array
  behavior, broadcasting, `out`, and `NamedTuple` output match the contract.
- [ ] Python exposes scalar categorical inputs as the generated enum and array
  inputs as its typed `EnumArray`; raw strings, integers, arbitrary arrays, and
  normalization aliases are not silently accepted.
- [ ] Generated enum type and member documentation reflects the enum and member
  descriptions without conflating them with a function binding description.
- [ ] A manual public module is justified and delegates to generated native
  ufuncs without duplicating formulas.

## Determinism and documentation

- [ ] Regeneration is deterministic and no marked generated file was edited.
- [ ] The transition to `implemented` has evidence that all required checks
  passed.
- [ ] Public docstrings and package metadata match source metadata and expose
  no repository-only specification paths.

## Blocking findings

Classify as blocking: schema or semantic failure; formula, unit, output-order,
categorical-type, lookup, or public-API mismatch; missing retained target or
verification test; unsupported IR; nondeterministic generation; unsubstantiated
status transition; or exposed repository-only specification paths.
