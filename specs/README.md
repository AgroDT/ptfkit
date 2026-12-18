# PTF Specifications

Each standalone YAML file in `functions/` describes one scientific source. Its
format is defined by [`schema/ptf-spec.schema.json`](./schema/ptf-spec.schema.json).

The matching file in `verification/` holds cases and optional output tolerances
keyed by function name. See [the verification schema](./schema/verification.schema.json)
and [verification policy](../docs/src/contributing/verification.md).

See [PTF source specifications](../docs/src/ptf-catalog/index.md) for a
user-oriented explanation of the format and its requirements.
