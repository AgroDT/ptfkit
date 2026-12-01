//! Trusted scientific identities for external EU-PTF v2 QRF objects.
use super::ModelError;
use anyhow::Result;
use serde::Deserialize;
use std::{collections::BTreeSet, fmt::Write as _, path::Path};

#[derive(Deserialize)]
pub(super) struct Collection {
    pub format_version: u32,
    pub format: String,
    pub distribution: String,
    pub models: Vec<Contract>,
}
#[derive(Deserialize)]
pub(super) struct Contract {
    pub id: usize,
    pub name: String,
    pub status: String,
    pub features: Vec<String>,
    pub mean_outputs: Vec<String>,
    pub quantile_outputs: Vec<String>,
    pub components: Vec<Component>,
    pub artifact: Artifact,
}
#[derive(Deserialize)]
pub(super) struct Component {
    pub parameter: String,
    pub transform: u32,
}
#[derive(Deserialize)]
pub(super) struct Artifact {
    pub sha256: String,
    pub bytes: usize,
}

pub(super) fn load_path(path: &Path) -> Result<Collection> {
    let collection: Collection =
        serde_json::from_slice(&std::fs::read(path).map_err(|source| {
            ModelError::ArtifactRead {
                path: path.to_owned(),
                source,
            }
        })?)
        .map_err(|source| ModelError::ArtifactJson {
            path: path.to_owned(),
            source,
        })?;
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    let valid = collection.format_version == 2
        && collection.format == "PTFKQF02"
        && collection.distribution == "external-only"
        && !collection.models.is_empty()
        && collection.models.iter().all(|m| {
            ids.insert(m.id)
                && names.insert(&m.name)
                && m.id > 0
                && u32::try_from(m.id).is_ok()
                && ["implemented", "inventoried", "blocked"].contains(&m.status.as_str())
                && (1..=9).contains(&m.features.len())
                && m.features.iter().collect::<BTreeSet<_>>().len() == m.features.len()
                && (1..=6).contains(&m.components.len())
                && (1..=7).contains(&m.mean_outputs.len())
                && m.quantile_outputs.len() == m.components.len()
                && m.components
                    .iter()
                    .all(|c| !c.parameter.is_empty() && c.transform <= 3)
                && m.artifact.sha256.len() == 64
                && m.artifact
                    .sha256
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                && (20..=64 * 1024 * 1024).contains(&m.artifact.bytes)
        });
    if !valid {
        return Err(ModelError::Artifact {
            path: path.to_owned(),
        }
        .into());
    }
    Ok(collection)
}

pub(super) fn tables(
    collection: &Collection,
    declarations: &std::collections::BTreeMap<usize, &crate::model::QrfModel>,
) -> (String, String, String) {
    let mut rs = String::from("const EUPTF2_MODELS: &[Euptf2Descriptor] = &[\n");
    let mut c = String::new();
    let mut py = String::from("_EUPTF2_CONTRACTS = {\n");
    for m in collection
        .models
        .iter()
        .filter(|m| declarations.contains_key(&m.id))
    {
        let declaration = declarations[&m.id];
        let defaults = declaration.quantiles[0]
            .probabilities
            .values()
            .map(|p| format!("{p:?}"))
            .collect::<Vec<_>>()
            .join(",");
        let count = declaration.quantiles[0].probabilities.len();
        let quoted = |v: &[String]| {
            v.iter()
                .map(|s| format!("{s:?}"))
                .collect::<Vec<_>>()
                .join(",")
        };
        let transforms = m
            .components
            .iter()
            .map(|c| c.transform.to_string())
            .collect::<Vec<_>>()
            .join(",");
        writeln!(rs,"Euptf2Descriptor {{ id:{}, name:{:?}, sha256:{:?}, inputs:&[{}], mean_outputs:&[{}], quantile_outputs:&[{}], transforms:&[{}],default_probabilities:&[{}] }},",
            m.id,m.name,m.artifact.sha256,quoted(&m.features),quoted(&m.mean_outputs),quoted(&m.quantile_outputs),transforms,defaults).unwrap();
        writeln!(
            c,
            "{{{},{:?},{:?},{},{},{},{{{}}},{{{}}},{{{}}},{},{{{}}}}},",
            m.id,
            m.name,
            m.artifact.sha256,
            m.features.len(),
            m.components.len(),
            m.mean_outputs.len(),
            quoted(&m.features),
            quoted(&m.mean_outputs),
            transforms,
            count,
            defaults
        )
        .unwrap();
        writeln!(
            py,
            "{:?}: (({},),({},),({},),({},)),",
            m.name,
            quoted(&m.features),
            quoted(&m.mean_outputs),
            quoted(&m.quantile_outputs),
            defaults
        )
        .unwrap();
    }
    rs.push_str("];\n");
    py.push_str("}\n");
    (rs, c, py)
}
