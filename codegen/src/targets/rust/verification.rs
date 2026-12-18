use std::collections::BTreeMap;

use quote::{format_ident, quote};

use crate::{
    model::{CompiledFunction, Output},
    output::GeneratedFile,
    targets::Tolerances,
};

#[cfg(test)]
pub(in crate::targets) fn render(
    functions: &[CompiledFunction],
    tolerances: &Tolerances,
) -> Vec<GeneratedFile> {
    let mut files = local(functions, tolerances);
    files.push(registry(&crate::targets::formula_metadata(functions)));
    files
}

pub(in crate::targets) fn local(
    functions: &[CompiledFunction],
    tolerances: &Tolerances,
) -> Vec<GeneratedFile> {
    let mut modules = BTreeMap::<_, Vec<_>>::new();
    for function in functions {
        let spec = &function.entry.spec.functions[function.function_index];
        let Some(_) = spec.verification_cases_file.as_deref() else {
            continue;
        };
        let slug = &function.entry.slug;
        modules
            .entry(slug)
            .or_default()
            .push(render_function(function, tolerances));
    }

    let mut files = Vec::new();
    for (slug, callbacks) in modules {
        files.push(GeneratedFile::new(
            format!("verification/generated/{slug}.rs").into(),
            format!(
                "{}\nuse crate::{{Case, tolerances as tol}};\n\n{}\n",
                super::HEADER,
                callbacks.join("\n\n")
            ),
        ));
    }

    files
}

pub(in crate::targets) fn registry(sources: &[crate::targets::Source]) -> GeneratedFile {
    let mut registry = format!(
        "{}\nuse crate::suite::{{Suite, function}};\n\n",
        super::HEADER
    );
    let mut suites = BTreeMap::<_, Vec<_>>::new();
    for source in sources {
        if source.callbacks.is_empty() {
            continue;
        }
        let slug = &source.slug;
        registry.push_str(&format!("mod {slug};\n"));
        let module = format_ident!("{slug}");
        for (file, name, weights) in &source.callbacks {
            let callback = format_ident!("{name}");
            let options = weights.then(|| quote!(, with_weights));
            suites
                .entry(file)
                .or_default()
                .push(quote! {function!(#module::#callback #options)});
        }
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
    GeneratedFile::new("verification/generated/mod.rs".into(), registry)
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
    let checks = quote!(#(#assertions)*);
    if crate::qrf::enabled(spec) {
        let binding = spec
            .implementation
            .as_ref()
            .unwrap()
            .qrf_model
            .as_ref()
            .unwrap();
        let model = &binding.name;
        let (load, calculate) = if let Some(selection) = &function.entry.spec.qrf_selection {
            let target = binding.target.as_deref().unwrap();
            let (method, ty) = crate::qrf::target_names(target);
            let prepare = format_ident!("prepare_{method}");
            let selector = format_ident!("{ty}");
            let variant = format_ident!("{}", crate::qrf::variant_name(target, model));
            let required = selection.required_predictors.iter().map(|name| {
                if spec.inputs.iter().any(|input| input.name() == name) {
                    quote!(case.input(#name)?)
                } else {
                    quote!(0.0)
                }
            });
            let optional = spec.inputs.iter().filter_map(|input| {
                let name = input.name();
                let setter = format_ident!("with_{name}");
                (!selection
                    .required_predictors
                    .iter()
                    .any(|required| required == name))
                .then(|| quote!(.#setter(case.input(#name)?)))
            });
            (
                quote!(crate::weights_directory(#slug).map(ptfkit::#source::QrfCollection::from_dir)),
                quote! {
                    let soil = ptfkit::#source::QrfInputs::new(#(#required),*) #(#optional)*;
                    let result = model.#prepare(ptfkit::#source::#selector::#variant, &soil)
                        .map_err(|error| error.to_string())?.calc().map_err(|error| error.to_string())?;
                },
            )
        } else {
            (
                quote!(crate::weights_directory(#slug).and_then(|directory| ptfkit::#source::QrfModel::from_dir(directory, #model))),
                quote!(let result = model.#call(#(#inputs),*).map_err(|error| error.to_string())?;),
            )
        };
        return format!(
            "pub(super) fn {call}(group: &mut crate::runner::Group) {{\n\
             let model = std::cell::LazyCell::new(|| {load});\n\n\
             group.run(|case: &Case| {{\n\
             let model = model.as_ref().map_err(|error| error.to_string())?;\n\
             {calculate}\n\n{checks}\n\nOk(())\n}});\n}}"
        );
    }
    let run = if crate::neural::public::enabled(spec) {
        let class = format_ident!("{}", crate::neural::public::model_class(&function.entry));
        quote! {
            let model = ptfkit::#source::#class::builtin().map_err(|error| error.to_string())?;
            let result = model.#call(#(#inputs,)* case.estimate()?).map_err(|error| error.to_string())?;
        }
    } else {
        quote!(let result = ptfkit::#source::#call(#(#inputs),*);)
    };
    format!(
        "pub(super) fn {call}(case: &Case) -> Result<(), String> {{\n{run}\n\n{checks}\n\nOk(())\n}}"
    )
}
