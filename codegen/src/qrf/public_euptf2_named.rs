//! Scientific named bindings and documentation for the shared QRF runtime.
use super::enabled;
use super::{ModelError, public_euptf2::Collection};
use crate::{
    model::Entry,
    neural::public::{Files, file},
};
use anyhow::Result;
use std::{collections::BTreeSet, fmt::Write as _};

#[derive(Default)]
pub(super) struct Methods {
    pub cpp: String,
    pub python: String,
    pub imports: Vec<String>,
}

pub(super) fn methods(entries: &[Entry]) -> Result<Methods> {
    let mut result = Methods::default();
    for entry in entries
        .iter()
        .filter(|e| e.spec.functions.iter().any(enabled))
    {
        let slug = &entry.slug;
        result.imports.push(slug.clone());
        for (index, f) in entry
            .spec
            .functions
            .iter()
            .enumerate()
            .filter(|(_, f)| enabled(f))
        {
            let binding = super::computation::model(entry, index)?;
            let name = &f.name;
            let ty = f.result_class().ok_or_else(|| ModelError::Contract {
                function: f.name.clone(),
            })?;
            let ct = binding.c_result.clone().unwrap_or_else(|| {
                format!(
                    "ptfkit_{}",
                    convert_case::Casing::to_case(&ty, convert_case::Case::Snake)
                )
            });
            let args = f.inputs.iter().map(|p| p.name()).collect::<Vec<_>>();
            let x = args.join(",");
            let ca = args
                .iter()
                .map(|p| format!("double {p}"))
                .collect::<Vec<_>>()
                .join(",");
            writeln!(result.cpp, "/// {}\ninline ::{ct} {name}({ca}) const {{{ct} out;if(::{name}(handle_,{x},&out)!=PTFKIT_MODEL_OK)throw QrfModelError();return out;}}", f.public_api.summary).unwrap();
            result
                .python
                .push_str(&python_signatures(name, &format!("{slug}.{ty}"), &args));
            let pa = args
                .iter()
                .map(|p| format!("{p}:ArrayLike"))
                .collect::<Vec<_>>()
                .join(",");
            writeln!(result.python,"    def {name}(self,*,{pa},out:{slug}.{ty}[NDArray[floating]]|None=None)->{slug}.{ty}[float]|{slug}.{ty}[NDArray[floating]]:\n        \"\"\"{}\"\"\"\n        if out is not None and not isinstance(out,{slug}.{ty}):\n            message='out must be a {ty} of arrays'\n            raise ValueError(message)\n        values=self._predict_fields({:?},[{x}],len({slug}.{ty}._fields),out)\n        return out if out is not None else cast('{slug}.{ty}[float]|{slug}.{ty}[NDArray[floating]]',{slug}.{ty}(*values))\n", f.public_api.summary,binding.name).unwrap();
        }
    }

    Ok(result)
}

fn python_signatures(name: &str, ty: &str, args: &[&str]) -> String {
    let scalar = args
        .iter()
        .map(|p| format!("{p}:float"))
        .collect::<Vec<_>>()
        .join(",");
    let array = args
        .iter()
        .map(|p| format!("{p}:ArrayLike"))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "\n    @overload\n    def {name}(self,*,{scalar},out:None=None)->{ty}[float]: ...\n    @overload\n    def {name}(self,*,{array},out:{ty}[NDArray[floating]]|None=None)->{ty}[NDArray[floating]]: ...\n"
    )
}

pub(super) fn render(collection: &Collection, entries: &[Entry]) -> Result<Files> {
    let mut files = Files::default();
    for entry in entries
        .iter()
        .filter(|e| e.spec.functions.iter().any(enabled))
    {
        files.append(render_entry(collection, entry)?);
    }
    Ok(files)
}
fn render_entry(collection: &Collection, entry: &Entry) -> Result<Files> {
    let slug = &entry.slug;
    let guard = format!("PTFKIT_{}_H", slug.to_ascii_uppercase());
    let functions: Vec<_> = entry
        .spec
        .functions
        .iter()
        .enumerate()
        .filter(|(_, f)| enabled(f))
        .collect();
    let contracts: Vec<_> = collection.models.iter().collect();
    let invalid = || ModelError::Contract {
        function: "EU-PTF v2 scientific bindings".into(),
    };
    let mut rs = String::from(
        "//! Original EU-PTF v2 functions with bundled model handles.\nuse crate::models::{Euptf2Model,ModelError};\n",
    );
    let mut c = String::from(&format!(
        "#ifndef {guard}\n#define {guard}\n#include <ptfkit/models.h>\n"
    ));
    let mut cpp = String::from(&format!(
        "module;\n#include <ptfkit/{slug}.h>\nexport module ptfkit.{slug};\nexport import ptfkit.models;\n"
    ));
    let mut py = String::from(
        "\"\"\"Original EU-PTF v2 functions and named default statistics.\"\"\"\nfrom __future__ import annotations\n\nfrom typing import Generic, NamedTuple, TypeVar\n\n\nT_co=TypeVar('T_co',covariant=True)\n",
    );
    let mut docs = String::new();
    let mut types = BTreeSet::new();
    let mut seen = BTreeSet::new();
    for (function_index, f) in functions {
        let binding = super::computation::model(entry, function_index)?;
        let m = contracts
            .iter()
            .find(|m| m.name == binding.name)
            .ok_or_else(invalid)?;
        super::computation::validate(entry, function_index, m)?;
        let name = f.name.clone();
        let expected = f
            .outputs
            .fields()
            .iter()
            .map(|f| f.name.clone())
            .collect::<Vec<_>>();
        if !seen.insert(m.id) {
            return Err(invalid().into());
        }
        let ty = f.public_api.result_class.as_deref().ok_or_else(invalid)?;
        let ct = binding.c_result.clone().unwrap_or_else(|| {
            format!(
                "ptfkit_{}",
                convert_case::Casing::to_case(&ty, convert_case::Case::Snake)
            )
        });
        let fields = f.outputs.fields();
        let nq = binding.quantiles[0].probabilities.len();
        let nv = m.components * nq;
        if types.insert(ty.to_owned()) {
            writeln!(rs,"/// Default statistics in original units.\n#[derive(Clone,Copy,Debug,PartialEq)]\npub struct {ty} {{").unwrap();
            c.push_str("typedef struct {\n");
            writeln!(py,"\nclass {ty}(NamedTuple,Generic[T_co]):\n    \"\"\"Default statistics in original units and parameter order.\"\"\"").unwrap();
            for field in fields {
                writeln!(
                    rs,
                    "/// {} ({})\npub {}:f64,",
                    field.description, field.reported_unit, field.name
                )
                .unwrap();
                writeln!(c, "double {}; /* {} */", field.name, field.reported_unit).unwrap();
                writeln!(py, "    {}: T_co", field.name).unwrap();
            }
            rs.push_str("}\n");
            writeln!(c, "}} {ct};").unwrap();
            writeln!(cpp, "export namespace ptfkit {{ using {ty}=::{ct}; }}").unwrap();
        }
        let args: Vec<_> = f.inputs.iter().map(|p| p.name()).collect();
        let ra = args
            .iter()
            .map(|p| format!("{p}:f64"))
            .collect::<Vec<_>>()
            .join(",");
        let ca = args
            .iter()
            .map(|p| format!("double {p}"))
            .collect::<Vec<_>>()
            .join(",");
        let x = args.join(",");
        let mut values: Vec<_> = (0..m.means).map(|i| format!("p.mean[{i}]")).collect();
        values.extend(
            (0..m.components).flat_map(|i| (0..nq).map(move |j| format!("p.quantiles[{i}][{j}]"))),
        );
        let assignments = expected
            .iter()
            .zip(&values)
            .map(|(field, value)| format!("{field}:{value}"))
            .collect::<Vec<_>>()
            .join(",");
        writeln!(rs,"/// {}\nimpl Euptf2Model {{pub fn {name}(&self,{ra})->Result<{ty},ModelError>{{let p=self.calculate({},&[{x}])?;Ok({ty}{{{assignments}}})}}}}",f.public_api.summary,m.id).unwrap();
        writeln!(c,"PTFKIT_MODEL_INLINE ptfkit_model_status {name}(const ptfkit_euptf2_model *model,{ca},{ct} *out){{if(!out)return PTFKIT_MODEL_INPUT;").unwrap();
        for field in &expected {
            writeln!(c, "out->{field}=NAN;").unwrap();
        }
        writeln!(c,"if(!model || model->id!={})return PTFKIT_MODEL_INPUT;double _ptfkit_inputs[]={{{x}}},mean[{}],q[{nv}];ptfkit_model_status status=ptfkit_detail_qrf_predict(model,_ptfkit_inputs,mean,q);if(status!=PTFKIT_MODEL_OK)return status;",m.id,m.means).unwrap();
        for (i, field) in expected.iter().enumerate() {
            let value = if i < m.means {
                format!("mean[{i}]")
            } else {
                format!("q[{}]", i - m.means)
            };
            writeln!(c, "out->{field}={value};").unwrap();
        }
        c.push_str("return PTFKIT_MODEL_OK;}\n");
        writeln!(docs,"\n## `{name}`\n\n{}\n\nOriginal object `{}`. Predictors in saved order:\n\n| Name | Unit | Definition |\n| --- | --- | --- |",f.public_api.summary,m.name).unwrap();
        for input in &f.inputs {
            if let crate::model::Input::Parameter(p) = input {
                writeln!(docs, "| `{}` | {} | {} |", p.name, p.unit, p.description).unwrap();
            }
        }
        writeln!(docs, "\nResult `{ct}`: {}.", expected.join(", "),).unwrap();
    }
    let reference = |usage: &str| {
        format!(
            "<!-- @generated by ptfkit-codegen; DO NOT EDIT. -->\n\n# EU-PTF v2 API\n\n{}\n\n{usage}\n{docs}",
            entry.spec.source.citation_apa
        )
    };
    c.push_str("#endif\n");
    Ok(Files {
        rust: vec![file(
            format!("{slug}.rs"),
            "// @generated by ptfkit-codegen; DO NOT EDIT.\n",
            rs,
        )],
        c: vec![file(
            format!("ptfkit/{slug}.h"),
            "/* @generated by ptfkit-codegen; DO NOT EDIT. */\n",
            c,
        )],
        cpp: vec![file(
            format!("{slug}.cppm"),
            "/* @generated by ptfkit-codegen; DO NOT EDIT. */\n",
            cpp,
        )],
        python: vec![file(
            format!("ptfkit/{slug}.py"),
            "# @generated by ptfkit-codegen; DO NOT EDIT.\n",
            py,
        )],
        c_docs: vec![file(
            format!("headers/{slug}.md"),
            "",
            reference(
                "Select a model with `ptfkit_euptf2_builtin`. Pass the model and an output structure to its named calculation function.",
            ),
        )],
        cpp_docs: vec![file(
            format!("modules/{slug}.md"),
            "",
            reference(
                "Select a model with `ptfkit::Euptf2Model::builtin` and call its named calculation method.",
            ),
        )],
        ..Files::default()
    })
}
