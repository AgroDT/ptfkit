use crate::model::QrfModel;
use std::{collections::BTreeMap, fmt::Write as _, path::Path};
pub(super) struct Collection {
    pub models: Vec<Contract>,
}
pub(super) struct Contract {
    pub id: usize,
    pub name: String,
    pub inputs: usize,
    pub means: usize,
    pub components: usize,
}
pub(super) fn tables(
    collection: &Collection,
    declarations: &BTreeMap<usize, &QrfModel>,
) -> (String, String, String) {
    let mut rust = String::from("static MODELS:&[Euptf2Model]=&[\n");
    let mut c = String::new();
    let mut symbols = String::new();
    let mut python = String::from("_STATISTICS = {\n");
    for contract in &collection.models {
        let model = declarations[&contract.id];
        let stem = Path::new(&model.artifact)
            .file_stem()
            .unwrap()
            .to_str()
            .unwrap();
        let symbol = format!(
            "ptfkit_qrf_{}",
            crate::neural::parameters::model_symbol(stem)
        );
        let probabilities = model.quantiles[0]
            .probabilities
            .values()
            .map(|p| format!("{p:?}"))
            .collect::<Vec<_>>()
            .join(",");
        let count = model.quantiles[0].probabilities.len();
        let Contract {
            id,
            name,
            inputs,
            components,
            means,
        } = contract;
        let trees = model.trees;
        writeln!(rust,"Euptf2Model{{id:{id},name:{name:?},trees:{trees},data:include_bytes!(\"../model_data/{stem}.bin\"),probabilities:&[{probabilities}]}},").unwrap();
        writeln!(symbols, "extern const unsigned char {symbol}[][897];").unwrap();
        writeln!(c,"{{{id},{name:?},{inputs},{components},{means},{trees},{symbol},{count},{{{probabilities}}}}},").unwrap();
        writeln!(
            python,
            "{name:?}: ({means},{components},({probabilities},)),"
        )
        .unwrap();
    }
    rust.push_str("];");
    python.push('}');
    (
        rust,
        format!(
            "{symbols}\nstatic const ptfkit_euptf2_model ptfkit_detail_qrf_models[]={{\n{c}}};"
        ),
        python,
    )
}
