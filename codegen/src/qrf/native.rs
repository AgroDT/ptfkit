//! Native descriptors and prepared bindings for source-defined QRF selection.

use std::fmt::Write as _;

use anyhow::Result;
use convert_case::{Case, Casing as _};

use super::{collection::Collection, selection::Plan};
use crate::{model::Entry, targets::c_result_name};

pub(super) fn api_name(entry: &Entry) -> Option<&str> {
    entry
        .spec
        .qrf_selection
        .as_ref()
        .map(|selection| selection.api_name.as_deref().unwrap_or(&entry.slug))
}

pub(super) fn descriptor(slug: &str, plan: &Plan<'_>) -> Result<String> {
    let mut c = format!("static const char *const ptfkit_detail_qrf_predictors_{slug}[]={{\n");
    for name in &plan.predictors {
        writeln!(c, "{name:?},")?;
    }
    c.push_str("};\n\n");

    for target in &plan.targets {
        let key = format!("{slug}_{}", target.method);
        writeln!(
            c,
            "static const ptfkit_qrf_variant ptfkit_detail_qrf_variants_{key}[]={{"
        )?;
        for variant in &target.variants {
            let inputs = variant
                .predictors
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join(",");
            writeln!(c, "{{{},{{{inputs}}}}},", variant.index)?;
        }
        writeln!(
            c,
            "}};\n\nstatic const ptfkit_qrf_selection_row ptfkit_detail_qrf_rows_{key}[]={{"
        )?;
        for (mask, variant) in &target.rows {
            writeln!(c, "{{UINT64_C({mask}),{}}},", variant + 1)?;
        }
        c.push_str("};\n\n");
    }

    writeln!(
        c,
        "static const ptfkit_qrf_target ptfkit_detail_qrf_targets_{slug}[]={{"
    )?;
    for target in &plan.targets {
        let key = format!("{slug}_{}", target.method);
        writeln!(
            c,
            "{{{:?},ptfkit_detail_qrf_variants_{key},{},ptfkit_detail_qrf_rows_{key},{}}},",
            target.name,
            target.variants.len(),
            target.rows.len()
        )?;
    }
    c.push_str("};\n\n");
    Ok(c)
}

pub(super) fn render(
    collection: &Collection<'_>,
    plan: &Plan<'_>,
    c: &mut String,
    cpp: &mut String,
) -> Result<()> {
    let slug = &collection.entry.slug;
    let api = api_name(collection.entry).expect("selection plan has a native API name");
    let prefix = format!("ptfkit_{api}");
    let class = api.to_case(Case::Pascal);
    write!(
        c,
        r#"
typedef ptfkit_qrf_source {prefix};

PTFKIT_MODEL_INLINE ptfkit_model_status {prefix}_from_dir(const char *directory, {prefix} **out) {{
    return ptfkit_detail_qrf_source_open(directory, {slug:?}, out);
}}

PTFKIT_MODEL_INLINE void {prefix}_free({prefix} *collection) {{
    ptfkit_detail_qrf_source_free(collection);
}}

typedef struct {{
"#
    )?;

    let mut batch = String::new();
    let mut cpp_inputs = String::new();
    let mut cpp_batch = String::new();
    let mut convert_inputs = String::new();
    let mut convert_batch = String::new();
    for (i, name) in plan.predictors.iter().enumerate() {
        if i < plan.required_count {
            writeln!(c, "double {name};")?;
            writeln!(batch, "ptfkit_qrf_column {name};")?;
            writeln!(cpp_inputs, "double {name};")?;
            writeln!(cpp_batch, "std::span<const double> {name};")?;
            writeln!(convert_inputs, "input.{name},")?;
            writeln!(
                convert_batch,
                "{{input.{name}.data(), input.{name}.size()}},"
            )?;
        } else {
            writeln!(c, "ptfkit_qrf_optional {name};")?;
            writeln!(batch, "ptfkit_qrf_optional_column {name};")?;
            writeln!(cpp_inputs, "std::optional<double> {name} = std::nullopt;")?;
            writeln!(
                cpp_batch,
                "std::optional<std::span<const double>> {name} = std::nullopt;"
            )?;
            writeln!(
                convert_inputs,
                "{{input.{name}.has_value(), input.{name}.value_or(0.0)}},"
            )?;
            writeln!(
                convert_batch,
                "input.{name} ? ::ptfkit_qrf_optional_column{{true, {{input.{name}->data(), input.{name}->size()}}}} : ::ptfkit_qrf_optional_column{{}},"
            )?;
        }
    }

    write!(
        c,
        "}} {prefix}_inputs;\n\n         /* Keep the columns valid and unchanged until the prepared batch is freed. */\n         typedef struct{{\n{batch}}} {prefix}_batch_inputs;\n"
    )?;
    write!(
        cpp,
        r#"
export namespace ptfkit {{
struct {class}Inputs {{
{cpp_inputs}
}};

/// Keep the columns valid and unchanged for the lifetime of a prepared batch.
struct {class}BatchInputs {{
{cpp_batch}
}};

/// Prepare pedotransfer functions using models from a local weights directory.
class {class} {{
    using Handle = std::unique_ptr<::{prefix}, decltype(&::{prefix}_free)>;
    Handle collection_;

    explicit {class}(Handle collection) : collection_(std::move(collection)) {{}}

    static ::{prefix}_inputs native(const {class}Inputs &input) {{
        return {{
{convert_inputs}        }};
    }}

    static ::{prefix}_batch_inputs native(const {class}BatchInputs &input) {{
        return {{
{convert_batch}        }};
    }}

public:
    static {class} from_dir(const char *directory) {{
        ::{prefix} *collection;
        check_qrf_status(::{prefix}_from_dir(directory, &collection));
        return {class}(Handle(collection, ::{prefix}_free));
    }}
"#
    )?;

    for (i, target) in plan.targets.iter().enumerate() {
        target_api(collection, plan, target, i, &prefix, &class, c, cpp)?;
    }

    cpp.push_str("};\n}\n");
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn target_api(
    collection: &Collection<'_>,
    plan: &Plan<'_>,
    target: &super::selection::Target<'_>,
    target_index: usize,
    prefix: &str,
    class: &str,
    c: &mut String,
    cpp: &mut String,
) -> Result<()> {
    let slug = &collection.entry.slug;
    let method = &target.method;
    let choice = format!("{prefix}_{method}");
    let prepared = format!("{choice}_prepared");
    let function = &collection.entry.spec.functions[target.variants[0].model.function_index];
    let result = c_result_name(target.result_type);
    let upper = choice.to_ascii_uppercase();
    let ty = &target.type_name;
    let fields = function.outputs.fields();
    let nout = fields.len();
    let mut copy = String::new();
    for (i, field) in fields.iter().enumerate() {
        writeln!(copy, "out->{} = values[{i}];", field.name)?;
    }

    writeln!(c, "\ntypedef enum{{\n{upper}_AUTO=0,")?;
    writeln!(cpp, "\nenum class {ty}{{\nAuto=::{upper}_AUTO,")?;
    for (i, variant) in target.variants.iter().enumerate() {
        let name = &variant.name;
        let constant = format!("{upper}_{}", name.to_ascii_uppercase());
        writeln!(c, "{constant}={},", i + 1)?;
        writeln!(cpp, "{name}=::{constant},")?;
    }
    writeln!(c, "}} {choice};")?;
    cpp.push_str("};\n");
    write!(
        c,
        r#"
typedef struct {{
    ptfkit_qrf_prepared inner;
}} {prepared};

PTFKIT_MODEL_INLINE void {prepared}_free({prepared} *prepared) {{
    if (prepared) {{
        ptfkit_detail_qrf_prepared_release(&prepared->inner);
        free(prepared);
    }}
}}

PTFKIT_MODEL_INLINE {choice} {prepared}_ptf(const {prepared} *prepared) {{
    return ({choice})prepared->inner.choice;
}}

PTFKIT_MODEL_INLINE size_t {prepared}_length(const {prepared} *prepared) {{
    return prepared->inner.length;
}}

PTFKIT_MODEL_INLINE ptfkit_model_status
ptfkit_detail_{choice}_prepare({prefix} *collection, {choice} choice, uint64_t available,
                               const double *values, const ptfkit_qrf_column *columns,
                               {prepared} **out, ptfkit_qrf_error *error) {{
    if (!collection || strcmp(collection->collection->name, {slug:?}) != 0) {{
        return ptfkit_detail_qrf_error(PTFKIT_MODEL_INPUT, error, "wrong collection", NULL, NULL);
    }}

    const ptfkit_qrf_target *target = &collection->collection->targets[{target_index}];
    {prepared} *prepared = ({prepared} *)malloc(sizeof(*prepared));
    if (!prepared) {{
        return ptfkit_detail_qrf_error(PTFKIT_MODEL_MEMORY, error, "cannot allocate preparation", NULL, NULL);
    }}

    ptfkit_model_status status = ptfkit_detail_qrf_prepare(
        collection, target, (size_t)choice, available, values, columns, &prepared->inner, error);
    if (status != PTFKIT_MODEL_OK) {{
        free(prepared);
        return status;
    }}

    *out = prepared;
    return PTFKIT_MODEL_OK;
}}
"#
    )?;

    for batch in [false, true] {
        let suffix = if batch { "_batch" } else { "" };
        let input_type = format!("{prefix}{suffix}_inputs");
        let (values, pointer, column, value_type) = if batch {
            ("columns", "NULL, columns", ".column", "ptfkit_qrf_column")
        } else {
            ("values", "values, NULL", ".value", "double")
        };
        let required = if plan.required_count == u64::BITS as usize {
            u64::MAX
        } else {
            (1_u64 << plan.required_count) - 1
        };
        let mut optional = String::new();
        let mut inputs = String::new();
        for (i, name) in plan.predictors.iter().enumerate() {
            if i < plan.required_count {
                writeln!(inputs, "input->{name},")?;
            } else {
                // Inactive optional C fields may have been left uninitialized.
                writeln!(inputs, "{},", if batch { "{NULL, 0}" } else { "0.0" })?;
                writeln!(
                    optional,
                    "if(input->{name}.present){{available |= UINT64_C({}); {values}[{i}]=input->{name}{column};}}",
                    1_u64 << i
                )?;
            }
        }
        write!(
            c,
            r#"
/// Prepare {method} using one chosen forest and validated inputs.
PTFKIT_MODEL_INLINE ptfkit_model_status
{prefix}_prepare_{method}{suffix}({prefix} *collection, {choice} choice, const {input_type} *input,
                                   {prepared} **out, ptfkit_qrf_error *error) {{
    if (!out) {{
        return ptfkit_detail_qrf_error(PTFKIT_MODEL_INPUT, error, "missing prepared output", NULL, NULL);
    }}
    *out = NULL;
    if (!input) {{
        return ptfkit_detail_qrf_error(PTFKIT_MODEL_INPUT, error, "missing inputs", NULL, NULL);
    }}

    uint64_t available = UINT64_C({required});
    {value_type} {values}[] = {{
{inputs}
    }};
{optional}
    return ptfkit_detail_{choice}_prepare(collection, choice, available, {pointer}, out, error);
}}
"#
        )?;
    }

    write!(
        c,
        r#"
PTFKIT_MODEL_INLINE void ptfkit_detail_{choice}_write({result} *out, const double *values) {{
{copy}
}}

PTFKIT_MODEL_INLINE ptfkit_model_status
{prepared}_calc(const {prepared} *prepared, {result} *out) {{
    if (!prepared || prepared->inner.batch || !out) {{
        return PTFKIT_MODEL_INPUT;
    }}

    double values[{nout}], samples[PTFKIT_QRF_MAX_TREES];
    ptfkit_model_status status =
        ptfkit_detail_qrf_prepared_eval(&prepared->inner, prepared->inner.scalar, values, samples);
    if (status == PTFKIT_MODEL_OK) {{
        ptfkit_detail_{choice}_write(out, values);
    }}

    return status;
}}

PTFKIT_MODEL_INLINE ptfkit_model_status
{prepared}_calc_batch(const {prepared} *prepared, {result} *out, size_t count) {{
    if (!prepared || !prepared->inner.batch || count != prepared->inner.length || (count && !out)) {{
        return PTFKIT_MODEL_INPUT;
    }}

    const ptfkit_qrf_prepared *inner = &prepared->inner;
    const ptfkit_qrf_model *forest = inner->forest;
    double row[PTFKIT_QRF_MAX_INPUTS], values[{nout}], samples[PTFKIT_QRF_MAX_TREES];
    for (size_t i = 0; i < count; ++i) {{
        for (size_t j = 0; j < forest->inputs; ++j) {{
            row[j] = inner->columns[j][i];
        }}

        ptfkit_model_status status = forest->calculate(forest, row, values, values + forest->means, samples);
        if (status != PTFKIT_MODEL_OK) {{
            return status;
        }}
        ptfkit_detail_{choice}_write(out + i, values);
    }}

    return PTFKIT_MODEL_OK;
}}
"#
    )?;
    write!(
        cpp,
        r#"
using Prepared{ty} = PreparedQrf<::{prepared}, ::{result}, {ty},
    ::{prepared}_free, ::{prepared}_ptf, ::{prepared}_calc>;

using Prepared{ty}Batch = PreparedQrfBatch<::{prepared}, ::{result}, {ty},
    ::{prepared}_free, ::{prepared}_ptf, ::{prepared}_length, ::{prepared}_calc_batch>;

Prepared{ty} prepare_{method}({ty} choice, const {class}Inputs &input) const {{
    const auto values = native(input);
    ::{prepared} *prepared;
    ::ptfkit_qrf_error error{{}};
    auto status = ::{prefix}_prepare_{method}(collection_.get(), static_cast<::{choice}>(choice),
                                             &values, &prepared, &error);
    check_qrf_status(status, &error);
    return Prepared{ty}(prepared);
}}

Prepared{ty}Batch prepare_{method}_batch({ty} choice, const {class}BatchInputs &input) const {{
    const auto values = native(input);
    ::{prepared} *prepared;
    ::ptfkit_qrf_error error{{}};
    auto status = ::{prefix}_prepare_{method}_batch(collection_.get(), static_cast<::{choice}>(choice),
                                                   &values, &prepared, &error);
    check_qrf_status(status, &error);
    return Prepared{ty}Batch(prepared);
}}
"#
    )?;
    Ok(())
}
