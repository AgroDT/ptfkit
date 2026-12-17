---
name: ptf-extract
description: Extract a user-supplied local paper into a validated draft PTF source specification. Use when a paper must become a YAML source file in specs/functions before human review; preserve missing or ambiguous scientific details as blockers and never generate targets.
---

# PTF Extract

## Invocation

Use `$ptf-extract <path-to-local-source-file>`.

Accept exactly one positional argument: a readable local regular file containing
the supplied paper or source material. Reject a missing argument, more than one
argument, a directory, a non-local path, or an unreadable file. Do not create or
change a specification when input validation fails; report `Blocked` and the
input error.

## Procedure

1. Read the supplied local paper, `specs/schema/ptf-spec.schema.json`,
   `specs/quantities.yaml`, `specs/units.yaml`, and
   `references/extraction-quality-gate.md`.
   If the source defines a finite categorical input or a table selected by that
   input, also read `references/categorical-lookups.md`.
2. Resolve every scalar output and record field to a stable quantity identifier
   and normalized unit identifier allowed by `specs/quantities.yaml`. Preserve the
   literal source notation in `reported_unit` and check it against the preferred
   notation or aliases in `specs/units.yaml`. If an identifier, allowed pair, or
   equivalent notation is absent, stop and ask
   the user to review a proposed identifier or unit entry, absolute tolerance,
   optional relative tolerance, and concise rationale. Include the output
   description and nearest analogous entries. Add the policy only after the
   user accepts or edits it; never silently invent a registry entry.
3. Extract only facts explicitly supported by the paper. Write its source
   YAML directly to `specs/functions/<apa_article_key>.yaml`, following
   `references/spec-template.yaml`. Check every source-derived identifier that
   will become an input, output, record field, or local implementation variable
   against the reserved keywords of every generated target language. If an
   identifier collides, do not rename it silently:
   record an explicit blocker, propose a portable replacement, and require the
   user to approve or edit that replacement before using it in the specification.
4. Add every source-published input-output example as a `published`
   verification case. If none exists, select physically meaningful
   inputs and calculate the expected outputs with simple reference code as
   described in `references/extraction-quality-gate.md`. Give each case an ID
   that is unique within its function and valid as a Rust test function name.
   Choose inline cases or the matching verification file per function using the
   verification guidance in `references/extraction-quality-gate.md`.
   Use descriptive lowercase `snake_case` identifiers and avoid Rust keywords.
   Specification validation checks uniqueness but does not validate Rust
   identifier syntax. Invalid names can cause Rust code generation or subsequent
   compilation to fail even after specification validation succeeds.
5. If the publication explicitly states an applicable output accuracy or
   resolution, optionally propose an override keyed by output name in external
   `tolerances` or inline `verification_tolerances`. Cite its `source_location`. Do not
   search indefinitely for one, put an override in a verification case, or use
   model-performance statistics such as RMSE as implementation tolerances.
6. Record missing or ambiguous computational-contract information as explicit
   blockers and set affected functions to `blocked`; otherwise set reviewed,
   complete functions to `ready-for-implementation`.
7. Run `cargo run --manifest-path codegen/Cargo.toml -- validate` and fix
   validation errors before finishing. When a nontrivial formula expression is
   repeated within one implementation, declare it once as an earlier local
   implementation variable and reference that variable; retain the published
   numeric lexemes and do not assign extra scientific semantics. Validation
   never justifies inferred science.

## Output

Return `Ready for user review` or `Blocked` with explicit blockers. Include the
exact paths of the source specification and any external case files created or
updated for review.

## Hard rules

- Do not set `implemented`, run target generation, or edit generated files.
- Do not invent formulas, units, published examples, applicability, or API
  details. Calculated verification inputs must satisfy the documented domain
  and physical constraints; fix independently calculated expected values in
  YAML and explain the choice in `rationale`.
- Do not call a calculated case independent, source-native, artifact-native,
  external validation, or evidence of model accuracy.
- Do not normalize, alias, abbreviate, or otherwise broaden source-defined
  categorical values. Keep enum member names, canonical textual values, lookup
  rows, and their evidence distinct.
- Never use a reserved keyword from any generated target language as an input,
  output, record-field, or local-variable name. A collision requires explicit
  user approval of the replacement name; extraction remains blocked until that
  approval is received.
- Use `snake_case` for `$defs` keys declaring quantitative input parameters or
  scalar outputs, for example `effective_porosity` and `water_content_pf00`.
  Lookup and tree keys also use `snake_case`: name lookups by their contents and
  selection key, such as `parameters_by_texture`, and trees by the quantity they
  compute, such as `water_content_33`. Add `_lookup` or `_tree` only when needed
  to distinguish otherwise ambiguous definition names.
  Use `PascalCase` for keys declaring enum types or record outputs, for example
  `UsdaTextureClass` and `Weynants2009PTFResult`. Apply these conventions to
  source-local and shared definitions; letter case does not determine the
  definition kind.
- Use `snake_case` for input argument names, scalar output names, record field
  names, and enum member names. Give every `type: record` output a `PascalCase`
  `name`, whether it is inline or declared in `$defs`; it names generated
  structures and classes. When a definition has a separate `name` field, follow
  the convention for that field's role as well as for the `$defs` key.
- Give every scalar output and record field a reviewed `quantity`, normalized
  `unit`, and literal `reported_unit`. Resolve aliases only within the quantity
  context and only when they preserve numerical values exactly. Never convert
  values through alias resolution. Tolerances belong to the quantity-unit pair;
  the unit registry owns identity and notation only.
- Use `generation.public_python: manual` only when the public wrapper cannot
  follow the standard generated API; it never opts the native NumPy ufunc out
  of generation.
