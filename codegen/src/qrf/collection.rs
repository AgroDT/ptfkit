use std::{collections::BTreeSet, fmt::Write as _};

use crate::model::{Entry, QrfModel};

use super::computation;

pub(super) struct Collection<'a> {
    pub entry: &'a Entry,
    pub models: Vec<Contract<'a>>,
}

pub(super) struct Contract<'a> {
    pub id: usize,
    pub function_index: usize,
    pub model: &'a QrfModel,
    pub inputs: usize,
}

impl<'a> Collection<'a> {
    pub fn from_entry(entry: &'a Entry, first_id: usize) -> anyhow::Result<Self> {
        let mut names = BTreeSet::new();
        let mut models = Vec::new();
        for (function_index, function) in entry.spec.functions.iter().enumerate() {
            if !super::enabled(function) {
                continue;
            }

            let model = computation::model(entry, function_index)?;
            anyhow::ensure!(
                model.trees > 0 && !model.quantiles.is_empty(),
                "empty forest in {}",
                function.name
            );
            anyhow::ensure!(
                names.insert(model.name.as_str()),
                "duplicate QRF model {} in {}",
                model.name,
                entry.slug
            );
            models.push(Contract {
                id: first_id + models.len(),
                function_index,
                model,
                inputs: function.inputs.len(),
            });
        }
        Ok(Self { entry, models })
    }

    pub fn files(&self) -> BTreeSet<&str> {
        self.models
            .iter()
            .map(|contract| contract.model.file.as_str())
            .collect()
    }

    pub fn tables(&self) -> (String, String) {
        let slug = &self.entry.slug;
        let key = slug.to_ascii_uppercase();
        let mut rust = format!("pub(crate) static QRF_{key}:&[Forest]=&[\n");
        let mut c = format!("static const ptfkit_qrf_model ptfkit_detail_qrf_models_{slug}[]={{\n");
        for contract in &self.models {
            let model = contract.model;
            let probabilities = model.quantiles[0]
                .probabilities
                .values()
                .map(|p| format!("{p:?}"))
                .collect::<Vec<_>>()
                .join(",");
            let count = model.quantiles[0].probabilities.len();
            let id = contract.id;
            let inputs = contract.inputs;
            let QrfModel {
                name, file, trees, ..
            } = model;
            let components = model.quantiles.len();
            let means = model.means.len();
            writeln!(rust,"Forest{{id:{id},name:{name:?},file:{file:?},trees:{trees},components:{components},probabilities:&[{probabilities}],calculate:calculation_{id}}},").unwrap();
            writeln!(c,"{{{id},{name:?},{file:?},{inputs},{components},{means},{trees},NULL,0,{count},{{{probabilities}}},ptfkit_detail_qrf_calculation_{id}}},").unwrap();
        }
        rust.push_str("];\n\n");
        c.push_str("};\n\n");
        if let Some(weights) = &self.entry.spec.qrf_weights {
            writeln!(
                rust,
                "#[cfg(feature = \"hf\")]\npub(crate) const QRF_{key}_HF: (&str, &str) = ({:?}, {:?});\n",
                weights.hf_repo, weights.revision,
            )
            .unwrap();
        }
        (rust, c)
    }
}
