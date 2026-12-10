use std::collections::{BTreeMap, BTreeSet};

use super::collection::Collection;

#[derive(Debug, thiserror::Error)]
pub(super) enum Error {
    #[error("QRF model {model} has no target in collection {source_slug}")]
    MissingTarget { source_slug: String, model: String },
    #[error("duplicate QRF predictor set {set} in collection {source_slug}")]
    DuplicateSet { source_slug: String, set: String },
    #[error("duplicate QRF predictor combination in set {set} of collection {source_slug}")]
    DuplicateCombination { source_slug: String, set: String },
    #[error("QRF set {set} in collection {source_slug} repeats required predictor {predictor}")]
    RepeatedPredictor {
        source_slug: String,
        set: String,
        predictor: String,
    },
    #[error("QRF set {set} in collection {source_slug} has no model for target {target}")]
    MissingModel {
        source_slug: String,
        set: String,
        target: String,
    },
    #[error(
        "QRF set {set} in collection {source_slug} references invalid model {model} for target {target}"
    )]
    InvalidModel {
        source_slug: String,
        set: String,
        target: String,
        model: String,
    },
}

pub(super) fn validate(collection: &Collection<'_>) -> Result<(), Error> {
    let entry = collection.entry;
    let Some(selection) = &entry.spec.qrf_selection else {
        return Ok(());
    };
    let mut targets = BTreeSet::new();
    let mut models = BTreeMap::new();
    for contract in &collection.models {
        let model = contract.model;
        let target = model
            .target
            .as_deref()
            .ok_or_else(|| Error::MissingTarget {
                source_slug: entry.slug.clone(),
                model: model.name.clone(),
            })?;
        targets.insert(target);
        models.insert(model.name.as_str(), target);
    }

    let required = selection
        .required_predictors
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    let mut names = BTreeSet::new();
    let mut combinations = BTreeSet::new();
    for set in &selection.sets {
        if !names.insert(&set.name) {
            return Err(Error::DuplicateSet {
                source_slug: entry.slug.clone(),
                set: set.name.clone(),
            });
        }
        let mut available = required.clone();
        for predictor in &set.optional_predictors {
            if !available.insert(predictor) {
                return Err(Error::RepeatedPredictor {
                    source_slug: entry.slug.clone(),
                    set: set.name.clone(),
                    predictor: predictor.clone(),
                });
            }
        }
        for (target, model) in &set.models {
            if models.get(model.as_str()).copied() != Some(target.as_str()) {
                return Err(Error::InvalidModel {
                    source_slug: entry.slug.clone(),
                    set: set.name.clone(),
                    target: target.clone(),
                    model: model.clone(),
                });
            }
        }
        for target in &targets {
            if !set.models.contains_key(*target) {
                return Err(Error::MissingModel {
                    source_slug: entry.slug.clone(),
                    set: set.name.clone(),
                    target: (*target).to_owned(),
                });
            }
        }
        if !combinations.insert(available) {
            return Err(Error::DuplicateCombination {
                source_slug: entry.slug.clone(),
                set: set.name.clone(),
            });
        }
    }
    Ok(())
}

/// Resolve the scientific recommendation table once for every target renderer.
pub(super) struct Plan<'a> {
    pub required_count: usize,
    pub predictors: Vec<&'a str>,
    pub targets: Vec<Target<'a>>,
}

pub(super) struct Target<'a> {
    pub name: &'a str,
    pub method: String,
    pub type_name: String,
    pub result_type: &'a str,
    pub variants: Vec<Variant<'a>>,
    pub rows: Vec<(u64, usize)>,
}

pub(super) struct Variant<'a> {
    pub name: String,
    pub model: &'a super::collection::Contract<'a>,
    pub index: usize,
    pub predictors: Vec<usize>,
}

pub(crate) fn target_names(name: &str) -> (String, String) {
    use convert_case::{Case, Casing as _};

    let words: Vec<_> = name.split('_').collect();
    let method = words
        .iter()
        .enumerate()
        .fold(String::new(), |mut method, (index, word)| {
            if index != 0 && !word.bytes().all(|byte| byte.is_ascii_digit()) {
                method.push('_');
            }
            method.push_str(&word.to_ascii_lowercase());
            method
        });
    let type_name = name.to_case(Case::Pascal);
    (method, type_name)
}

pub(crate) fn variant_name(target: &str, model: &str) -> String {
    use convert_case::{Case, Casing as _};
    model
        .strip_prefix(target)
        .and_then(|suffix| suffix.strip_prefix('_'))
        .unwrap_or(model)
        .to_case(Case::Pascal)
}

impl<'a> Plan<'a> {
    pub fn from_collection(collection: &'a Collection<'a>) -> anyhow::Result<Option<Self>> {
        let Some(selection) = &collection.entry.spec.qrf_selection else {
            return Ok(None);
        };
        validate(collection)?;
        let functions = &collection.entry.spec.functions;
        let mut predictors: Vec<_> = selection
            .required_predictors
            .iter()
            .map(String::as_str)
            .collect();
        let optional: BTreeSet<_> = selection
            .sets
            .iter()
            .flat_map(|set| set.optional_predictors.iter().map(String::as_str))
            .chain(collection.models.iter().flat_map(|model| {
                functions[model.function_index]
                    .inputs
                    .iter()
                    .map(crate::model::Input::name)
            }))
            .filter(|predictor| !predictors.contains(predictor))
            .collect();
        let required_count = predictors.len();
        predictors.extend(optional);
        anyhow::ensure!(
            predictors.len() <= u64::BITS as usize,
            "too many QRF selection predictors in {}",
            collection.entry.slug
        );
        let predictor_indices: BTreeMap<_, _> = predictors
            .iter()
            .enumerate()
            .map(|(index, name)| (*name, index))
            .collect();
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for (index, model) in collection.models.iter().enumerate() {
            if let Some(target) = model.model.target.as_deref() {
                groups.entry(target).or_default().push((index, model));
            }
        }

        let mut targets = Vec::new();
        let mut method_names = BTreeSet::new();
        let mut type_names = BTreeSet::new();
        for (name, models) in groups {
            let (method, type_name) = target_names(name);
            anyhow::ensure!(
                method_names.insert(method.clone()) && type_names.insert(type_name.clone()),
                "duplicate normalized QRF target {name} in {}",
                collection.entry.slug
            );
            let first = &functions[models[0].1.function_index];
            let Some(result_type) = first.result_class() else {
                anyhow::bail!("missing result class for QRF target {name}");
            };
            let mut variant_names = BTreeSet::from(["Auto".to_owned()]);
            let mut indices = BTreeMap::new();
            let mut variants = Vec::new();
            for (index, model) in models {
                let function = &functions[model.function_index];
                anyhow::ensure!(
                    function.result_class() == Some(result_type)
                        && function
                            .outputs
                            .fields()
                            .iter()
                            .map(|field| &field.name)
                            .eq(first.outputs.fields().iter().map(|field| &field.name)),
                    "incompatible result record for QRF model {} in target {name}",
                    model.model.name
                );
                let variant = variant_name(name, &model.model.name);
                anyhow::ensure!(
                    variant
                        .as_bytes()
                        .first()
                        .is_some_and(u8::is_ascii_alphabetic)
                        && variant_names.insert(variant.clone()),
                    "invalid or duplicate QRF variant {variant} in target {name}"
                );
                indices.insert(model.model.name.as_str(), variants.len());
                variants.push(Variant {
                    name: variant,
                    model,
                    index,
                    predictors: function
                        .inputs
                        .iter()
                        .map(|input| predictor_indices[input.name()])
                        .collect(),
                });
            }
            let rows = selection
                .sets
                .iter()
                .map(|set| {
                    let mask = selection
                        .required_predictors
                        .iter()
                        .chain(&set.optional_predictors)
                        .fold(0_u64, |mask, predictor| {
                            mask | (1 << predictor_indices[predictor.as_str()])
                        });
                    (mask, indices[set.models[name].as_str()])
                })
                .collect();
            targets.push(Target {
                name,
                method,
                type_name,
                result_type,
                variants,
                rows,
            });
        }
        Ok(Some(Self {
            required_count,
            predictors,
            targets,
        }))
    }
}
