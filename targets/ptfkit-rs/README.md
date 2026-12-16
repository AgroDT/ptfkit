# ptfkit for Rust

Rust implementations of the pedotransfer functions provided by ptfkit.
Functions use `f64` inputs and outputs and are grouped into modules named after
their source publications.

## Installation

```toml
[dependencies]
ptfkit = "0.5.0"
```

## Usage

```rust
use ptfkit::jabro1992::calc_ptf_jabro1992;

let k_sat = calc_ptf_jabro1992(20.0, 30.0, 1.3);
```

## Parsing enum values

Shared and source-specific enums implement `std::str::FromStr`. Pass the exact
YAML value name to `str::parse`. Matching is case-sensitive and preserves
whitespace. An unknown name returns a `String` containing the enum type and
the rejected input.

```rust
use ptfkit::soil::UsdaTextureClass;

assert_eq!("loamy_sand".parse(), Ok(UsdaTextureClass::LoamySand));
assert!("LoamySand".parse::<UsdaTextureClass>().is_err());
assert!(" loamy_sand".parse::<UsdaTextureClass>().is_err());
```

QRF selectors accept the full YAML model name (such as `AWC_PTF01`) or
`auto` for automatic selection. Estimate modes use `arithmetic`, `log10` and
`geometric`. The generated `ModelError::Input` variant accepts `input`.

## Features

The `inline` feature is enabled by default. It marks generated PTF functions
with `#[inline]`, making their bodies available to downstream optimization and
letting the compiler decide whether inlining is beneficial at each call site.
This is useful when an application evaluates several PTFs in a single pass over
a dataset while keeping control of its own data layout and iteration strategy.

For example, two saturated hydraulic conductivity estimates can be collected
in separate arrays during the same pass over the input data:

```rust
use ptfkit::ferrerjulia2004::{
    calc_ptf_ferrerjulia2004_campbell_shiozawa,
    calc_ptf_ferrerjulia2004_saxton,
};

let sand = [50.0, 42.0, 61.0];
let clay = [25.0, 31.0, 18.0];
let mut campbell_shiozawa = Vec::with_capacity(sand.len());
let mut saxton = Vec::with_capacity(sand.len());

for i in 0..sand.len() {
    campbell_shiozawa.push(calc_ptf_ferrerjulia2004_campbell_shiozawa(
        sand[i], clay[i],
    ));
    saxton.push(calc_ptf_ferrerjulia2004_saxton(sand[i], clay[i]));
}
```

To disable the inline hint, disable the crate's default features:

```toml
[dependencies]
ptfkit = { version = "0.5.0", default-features = false }
```

## EU-PTF v2

Prepare a prediction with either a published recommendation or an explicit PTF.

```rust
use ptfkit::models::{Awc2, Euptf2, Euptf2BatchInputs, Euptf2Inputs};

let euptf2 = Euptf2::from_dir("path/to/weights");

// Sand, silt, clay and organic carbon are mass percentages. Depth is in cm.
let soil = Euptf2Inputs::new(1.0, 53.0, 46.0, 60.0).with_oc(1.69);
let prepared = euptf2.prepare_awc2(Awc2::Auto, &soil)?;
let statistics = prepared.calc()?;

let batch = Euptf2BatchInputs::new(&[1.0, 3.4], &[53.0, 58.1], &[46.0, 38.6], &[60.0, 20.0]);
let results = euptf2.prepare_awc2_batch(Awc2::Ptf01, batch)?.calc()?;
# Ok::<(), Box<dyn std::error::Error>>(())
```

Preparation resolves the PTF and validates its inputs. Calls on the same
collection reuse loaded forests. Enable the `hf` feature to use
`Euptf2::download()?` with the pinned Hugging Face Hub revision.
Set `HF_HUB_OFFLINE=1` to reuse the existing Hub cache offline.

## Documentation

- [Rust API on docs.rs](https://docs.rs/ptfkit/)
- [PTF source catalogue](https://agrodt.github.io/ptfkit/ptf-catalog/)
- [Repository](https://github.com/AgroDT/ptfkit)

The applicability of each PTF depends on the dataset, territory, measurement
methods, and variable ranges reported by its source publication.
