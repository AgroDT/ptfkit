//! Scientific named bindings and documentation for the shared QRF runtime.

use super::{ModelError, collection::Collection};
use crate::{
    neural::public::{Files, file},
    targets::c_result_name,
};
use anyhow::Result;
use std::{collections::BTreeSet, fmt::Write as _};

#[derive(Default)]
pub(super) struct Methods {
    pub cpp: String,
    pub python: String,
}

fn methods(collection: &Collection<'_>) -> Result<Methods> {
    let mut result = Methods::default();
    let entry = collection.entry;
    for contract in &collection.models {
        let f = &entry.spec.functions[contract.function_index];
        let binding = contract.model;
        let name = &f.name;
        let ty = f.result_class().ok_or_else(|| ModelError::Contract {
            function: f.name.clone(),
        })?;
        let ct = c_result_name(ty);
        let args = f.inputs.iter().map(|p| p.name()).collect::<Vec<_>>();
        let x = args.join(",");
        let ca = args
            .iter()
            .map(|p| format!("double {p}"))
            .collect::<Vec<_>>()
            .join(",");
        writeln!(
            result.cpp,
            "/// {}\ninline ::{ct} {name}({ca}) const {{\n\
                 {ct} out;\n\
                 if (::{name}(model_.get(), {x}, &out) != PTFKIT_MODEL_OK) {{\n\
                 throw QrfModelError();\n\
                 }}\n\n\
                 return out;\n\
                 }}\n",
            f.public_api.summary
        )
        .unwrap();
        result.python.push_str(&python_signatures(name, ty, &args));
        let pa = args
            .iter()
            .map(|p| format!("{p}:ArrayLike"))
            .collect::<Vec<_>>()
            .join(",");
        writeln!(result.python,"    def {name}(self,*,{pa},out:{ty}[NDArray[floating]]|None=None)->{ty}[float]|{ty}[NDArray[floating]]:\n        \"\"\"{}\"\"\"\n        if out is not None and not isinstance(out,{ty}):\n            message='out must be a {ty} of arrays'\n            raise ValueError(message)\n        values=self._predict_fields({:?},[{x}],len({ty}._fields),out)\n        return out if out is not None else cast('{ty}[float]|{ty}[NDArray[floating]]',{ty}(*values))\n", f.public_api.summary,binding.name).unwrap();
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

pub(super) fn render(collection: &Collection<'_>) -> Result<Files> {
    let entry = collection.entry;
    let slug = &entry.slug;
    let key = slug.to_ascii_uppercase();
    let guard = format!("PTFKIT_{key}_H");
    let plan = super::selection::Plan::from_collection(collection)?;
    let mut rs = if let Some(plan) = &plan {
        super::prepared::render(collection, plan)?
    } else {
        format!(
            "//! Quantile regression forest predictions and statistics.\n\n\
         use crate::models::{{ModelError,QRF_{key},QrfForest}};\n\
         use std::{{io,path::Path}};\n\n\
         /// A selected forest in this collection.\n\
         #[derive(Debug)]\n\
         pub struct QrfModel(QrfForest);\n\n\
         impl QrfModel {{\n\
         /// Load a named forest from the supplied directory.\n\
         pub fn from_dir(directory: impl AsRef<Path>, name: &str) -> io::Result<Self> {{\n\
         QrfForest::from_dir(directory, name, QRF_{key}).map(Self)\n\
         }}\n\
         }}\n"
        )
    };
    if plan.is_none() && entry.spec.qrf_weights.is_some() {
        writeln!(
            rs,
            "\n#[cfg(feature = \"hf\")]\n\
             impl QrfModel {{\n\
             /// Download this collection and open the selected forest.\n\
             pub fn download(name: &str) -> io::Result<Self> {{\n\
             use crate::models::{{QRF_{key}_HF, download_weights}};\n\
             let (repository, revision) = QRF_{key}_HF;\n\
             let files = QRF_{key}.iter().map(|model| model.file);\n\
             let directory = download_weights(repository, revision, files)?;\n\
             Self::from_dir(directory, name)\n\
             }}\n\
             }}"
        )
        .unwrap();
    }
    let mut c = format!("#ifndef {guard}\n#define {guard}\n\n#include <ptfkit/models.h>\n\n");
    let cpp_headers = if plan.is_some() {
        "#include <memory>\n#include <optional>\n#include <span>\n#include <utility>\n"
    } else {
        ""
    };
    let mut cpp = format!(
        "module;\n#include <ptfkit/{slug}.h>\n{cpp_headers}\nexport module ptfkit.{slug};\n\
         export import ptfkit.qrf;\n\n"
    );
    let mut py = String::new();
    let mut docs = String::new();
    let mut types = BTreeSet::new();
    for m in &collection.models {
        let function_index = m.function_index;
        let f = &entry.spec.functions[function_index];
        let binding = m.model;
        let invalid = || ModelError::Contract {
            function: f.name.clone(),
        };
        super::computation::validate(entry, m)?;
        let name = &f.name;
        let expected = f
            .outputs
            .fields()
            .iter()
            .map(|field| field.name.clone())
            .collect::<Vec<_>>();
        let ty = f.public_api.result_class.as_deref().ok_or_else(invalid)?;
        let ct = c_result_name(ty);
        let fields = f.outputs.fields();
        let nq = binding.quantiles[0].probabilities.len();
        let nv = binding.quantiles.len() * nq;
        if types.insert(ty.to_owned()) {
            writeln!(rs,"\n/// Default statistics in original units.\n#[derive(Clone,Copy,Debug,PartialEq)]\npub struct {ty} {{").unwrap();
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
            writeln!(c, "}} {ct};\n").unwrap();
            writeln!(cpp, "export namespace ptfkit {{ using {ty}=::{ct}; }}\n").unwrap();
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
        if plan.is_none() {
            let assignments = expected
                .iter()
                .map(|field| {
                    format!("{field}: values.next().expect(\"generated QRF result field\")")
                })
                .collect::<Vec<_>>()
                .join(",");
            writeln!(rs,"\n/// {}\nimpl QrfModel {{pub fn {name}(&self,{ra})->Result<{ty},ModelError>{{let mut values=self.0.calculate({},&[{x}])?.values();Ok({ty}{{{assignments}}})}}}}",f.public_api.summary,m.id).unwrap();
        }
        if plan.is_none() {
            writeln!(
            c,
            "PTFKIT_MODEL_INLINE ptfkit_model_status {name}(const ptfkit_qrf_model *model,{ca},{ct} *out){{\n\
             if (!out) {{\n\
             return PTFKIT_MODEL_INPUT;\n\
             }}\n"
        )
        .unwrap();
            for field in &expected {
                writeln!(c, "out->{field}=NAN;").unwrap();
            }
            writeln!(
                c,
                "\nif (!model || model->id!={}) {{\n\
             return PTFKIT_MODEL_INPUT;\n\
             }}\n\n\
             double _ptfkit_inputs[]={{{x}}},mean[{}],q[{nv}];\n\
             ptfkit_model_status status=ptfkit_detail_qrf_predict(model,_ptfkit_inputs,mean,q);\n\
             if (status != PTFKIT_MODEL_OK) {{\n\
             return status;\n\
             }}\n",
                m.id,
                binding.means.len()
            )
            .unwrap();
            for (i, field) in expected.iter().enumerate() {
                let value = if i < binding.means.len() {
                    format!("mean[{i}]")
                } else {
                    format!("q[{}]", i - binding.means.len())
                };
                writeln!(c, "out->{field}={value};").unwrap();
            }
            c.push_str("return PTFKIT_MODEL_OK;\n}\n\n");
        }
        let heading = if plan.is_some() { &binding.name } else { name };
        writeln!(docs,"\n## `{heading}`\n\n{}\n\nOriginal object `{}`. Predictors in saved order:\n\n| Name | Unit | Definition |\n| --- | --- | --- |",f.public_api.summary,binding.name).unwrap();
        for input in &f.inputs {
            if let crate::model::Input::Parameter(p) = input {
                writeln!(docs, "| `{}` | {} | {} |", p.name, p.unit, p.description).unwrap();
            }
        }
        writeln!(docs, "\nResult `{ct}`: {}.", expected.join(", "),).unwrap();
    }
    let reference = |usage: &str| {
        format!(
            "<!-- @generated by ptfkit-codegen; DO NOT EDIT. -->\n\n# Quantile Regression Forest API\n\n{}\n\n{usage}\n{docs}",
            entry.spec.source.citation_apa
        )
    };
    if let Some(plan) = &plan {
        super::native::render(collection, plan, &mut c, &mut cpp)?;
    }
    c.push_str("#endif\n");
    let source = if let Some(weights) = &entry.spec.qrf_weights {
        let paths = collection
            .files()
            .iter()
            .map(|path| format!("{path:?},"))
            .collect::<String>();
        format!(
            "HF_REPOSITORY={:?}\nHF_REVISION={:?}\nWEIGHT_FILES=({paths})\n\n\n",
            weights.hf_repo, weights.revision,
        )
    } else {
        String::new()
    };
    let (python_model, legacy_cpp) = if let Some(plan) = &plan {
        (
            super::python::render(slug, plan, &py, &source, entry.spec.qrf_weights.is_some()),
            None,
        )
    } else {
        let named = methods(collection)?;
        let python_model = include_str!("models.py.in")
            .replace("@SOURCE@", &source)
            .replace("@RESULTS@", &py)
            .replace("@SLUG@", slug)
            .replace(
                "@HF_SOURCE@",
                if entry.spec.qrf_weights.is_some() {
                    "    _hf_source = (HF_REPOSITORY, HF_REVISION, WEIGHT_FILES)\n"
                } else {
                    ""
                },
            )
            .replace("@NAMED_METHODS@", &named.python);
        (python_model, Some(named.cpp))
    };
    if let Some(legacy_cpp) = legacy_cpp {
        write!(
            cpp,
            "\nexport namespace ptfkit::{slug}_qrf {{\n\
         class Model : private QrfForest {{\n\
         using QrfForest::QrfForest;\n\
         public:\n\
         static Model from_dir(const char *directory, const char *name) {{\n\
         return Model(load(directory,{slug:?},name));\n\
         }}\n\n{legacy_cpp}\n\
         }};\n\
         }}\n",
        )?;
    }
    let (c_usage, cpp_usage) = if let Some(api) = super::native::api_name(entry) {
        use convert_case::{Case, Casing as _};
        let class = api.to_case(Case::Pascal);
        (
            format!(
                "Open a weights directory with `ptfkit_{api}_from_dir`. Use `ptfkit_{api}_prepare_<target>` or its `_batch` form with a typed selector. Run the corresponding prepared calculation and release both handles.\n\nThe listings below describe the available forests and their predictors."
            ),
            format!(
                "Open a weights directory with `ptfkit::{class}::from_dir`. Prepare a target with its typed selector and call `calc()` on the prepared object.\n\nThe listings below describe the available forests and their predictors."
            ),
        )
    } else {
        (
            format!(
                "Select a model with `ptfkit_qrf_from_dir` for the `{slug}` collection. Pass the model and an output structure to its named calculation function."
            ),
            format!(
                "Select a model with `ptfkit::{slug}_qrf::Model::from_dir` and call its named calculation method."
            ),
        )
    };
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
            python_model,
        )],
        c_docs: vec![file(format!("headers/{slug}.md"), "", reference(&c_usage))],
        cpp_docs: vec![file(
            format!("modules/{slug}.md"),
            "",
            reference(&cpp_usage),
        )],
        ..Files::default()
    })
}
