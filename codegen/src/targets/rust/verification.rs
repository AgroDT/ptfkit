use std::collections::BTreeMap;

use quote::{format_ident, quote};

use crate::{
    model::{CompiledFunction, Output},
    output::GeneratedFile,
    targets::Tolerances,
};

pub(in crate::targets) fn render(
    functions: &[CompiledFunction],
    tolerances: &Tolerances,
) -> Vec<GeneratedFile> {
    let mut suites = BTreeMap::<_, Vec<_>>::new();
    let mut modules = BTreeMap::<_, Vec<_>>::new();
    for function in functions {
        let spec = &function.entry.spec.functions[function.function_index];
        let Some(file) = spec.verification_cases_file.as_deref() else {
            continue;
        };
        let slug = &function.entry.slug;
        let module = format_ident!("{slug}");
        let callback = format_ident!("{}", spec.name);
        suites.entry(file).or_default().push(quote! {
            function!(#module::#callback)
        });
        modules
            .entry(slug)
            .or_default()
            .push(render_function(function, tolerances));
    }

    let mut registry = format!(
        "{}\nuse crate::suite::{{Suite, function}};\n\n",
        super::HEADER
    );
    let mut files = Vec::new();
    for (slug, callbacks) in modules {
        registry.push_str(&format!("mod {slug};\n"));
        files.push(GeneratedFile::new(
            format!("verification/generated/{slug}.rs").into(),
            format!(
                "{}\nuse crate::{{Case, tolerances as tol}};\n\n{}\n",
                super::HEADER,
                callbacks.join("\n\n")
            ),
        ));
    }

    let suites = suites.into_iter().map(|(file, functions)| {
        quote! {
            Suite {
                file: #file,
                functions: &[#(#functions),*],
            }
        }
    });
    let declaration = quote! {
        pub(super) const SUITES: &[Suite] = &[#(#suites),*];
    };
    registry.push_str(&format!("\n{declaration}\n"));
    files.push(GeneratedFile::new(
        "verification/generated/mod.rs".into(),
        registry,
    ));
    files
}

fn render_function(function: &CompiledFunction, tolerances: &Tolerances) -> String {
    let spec = &function.entry.spec.functions[function.function_index];
    let name = &spec.name;
    let slug = &function.entry.slug;
    let source = format_ident!("{slug}");
    let call = format_ident!("{name}");
    let inputs = spec.inputs.iter().map(|input| {
        let name = input.name();
        if input.enum_type().is_some() {
            quote!(case.choice(#name)?)
        } else {
            quote!(case.input(#name)?)
        }
    });
    let assertions = spec
        .outputs
        .fields()
        .iter()
        .zip(&function.output_tolerances)
        .map(|(field, tolerance)| {
            let name = &field.name;
            let actual = match &function.core.output {
                Output::Scalar => quote!(result),
                Output::Struct(_) => {
                    let field = format_ident!("{name}");
                    quote!(result.#field)
                }
            };
            let policy = format_ident!("{}", tolerances.name(tolerance));
            quote!(case.check_expected(#name, #actual, tol::#policy)?;)
        });
    let run = if crate::neural::public::enabled(spec) {
        let class = format_ident!("{}", crate::neural::public::model_class(&function.entry));
        quote! {
            let model = ptfkit::#source::#class::builtin().map_err(|error| error.to_string())?;
            let result = model.#call(#(#inputs,)* case.estimate()?).map_err(|error| error.to_string())?;
        }
    } else {
        quote!(let result = ptfkit::#source::#call(#(#inputs),*);)
    };
    let checks = quote!(#(#assertions)*);
    format!(
        "pub(super) fn {call}(case: &Case) -> Result<(), String> {{\n{run}\n\n{checks}\n\nOk(())\n}}"
    )
}
