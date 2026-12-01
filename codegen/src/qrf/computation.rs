//! Generate QRF composition from the ordinary semantic expression graph.
use super::public_euptf2::Contract;
use crate::{
    model::{Entry, QrfModel},
    semantic::{self, Expr, Reference, VariableValue},
};
use std::{collections::BTreeSet, fmt::Write as _};

#[derive(Debug, thiserror::Error)]
pub(crate) enum ComputationError {
    #[error("{function}: QRF calculation has no model parameter declaration")]
    MissingModel { function: String },
    #[error("{function}: invalid QRF output bindings or component contract")]
    Contract { function: String },
    #[error("{function}: mean output `{variable}` depends on a quantile")]
    QuantileMean { function: String, variable: String },
    #[error("{function}: QRF arguments depend on a quantile")]
    QuantileArgument { function: String },
    #[error("{function}: unsupported operation in a QRF calculation")]
    Operation { function: String },
}

pub(super) fn model(entry: &Entry, index: usize) -> Result<&QrfModel, ComputationError> {
    let function = &entry.spec.functions[index];
    function
        .implementation
        .as_ref()
        .and_then(|i| i.qrf_model.as_ref())
        .ok_or_else(|| ComputationError::MissingModel {
            function: function.name.clone(),
        })
}

fn depends_on_quantile(expr: &Expr, dependencies: &[bool]) -> bool {
    match expr {
        Expr::Number(_) | Expr::Reference(Reference::Input(_)) => false,
        Expr::Reference(Reference::Variable(i)) => dependencies[*i],
        Expr::Field { field, .. } => field == "quantile",
        Expr::Unary { operand, .. } => depends_on_quantile(operand, dependencies),
        Expr::Binary { left, right, .. } => {
            depends_on_quantile(left, dependencies) || depends_on_quantile(right, dependencies)
        }
        Expr::Call { args, .. } => args.iter().any(|a| depends_on_quantile(a, dependencies)),
    }
}

pub(super) fn validate(
    entry: &Entry,
    index: usize,
    contract: &Contract,
) -> Result<(), ComputationError> {
    let function = &entry.spec.functions[index];
    let declaration = model(entry, index)?;
    let invalid = || ComputationError::Contract {
        function: function.name.clone(),
    };
    let ir = entry.implementations[index].as_ref().ok_or_else(invalid)?;
    let defaults = &declaration
        .quantiles
        .first()
        .ok_or_else(invalid)?
        .probabilities;
    let mut fields = declaration
        .means
        .iter()
        .map(|m| m.variable.as_str())
        .collect::<Vec<_>>();
    fields.extend(
        declaration
            .quantiles
            .iter()
            .flat_map(|q| q.probabilities.keys().map(String::as_str)),
    );
    if declaration.name != contract.name
        || function.inputs.len() != contract.features.len()
        || function
            .inputs
            .iter()
            .any(|i| !matches!(i, crate::model::Input::Parameter(_)))
        || declaration
            .means
            .iter()
            .map(|m| &m.name)
            .ne(contract.mean_outputs.iter())
        || declaration
            .quantiles
            .iter()
            .map(|q| &q.name)
            .ne(contract.quantile_outputs.iter())
        || fields.iter().copied().collect::<BTreeSet<_>>().len() != fields.len()
        || function
            .outputs
            .fields()
            .iter()
            .map(|f| f.name.as_str())
            .ne(fields)
        || declaration
            .quantiles
            .iter()
            .any(|q| q.probabilities.values().ne(defaults.values()))
        || defaults.is_empty()
        || defaults.len() > 64
        || defaults.values().any(|p| !(*p > 0.0 && *p < 1.0))
    {
        return Err(invalid());
    }
    let mut dependencies = Vec::new();
    for variable in &ir.variables {
        let dependent = match &variable.value {
            VariableValue::Expression(expr) => depends_on_quantile(expr, &dependencies),
            VariableValue::Qrf(stats) => {
                if stats.component >= contract.components.len()
                    || stats.arguments.len() != contract.features.len()
                {
                    return Err(invalid());
                }
                if stats
                    .arguments
                    .iter()
                    .any(|a| depends_on_quantile(a, &dependencies))
                {
                    return Err(ComputationError::QuantileArgument {
                        function: function.name.clone(),
                    });
                }
                false
            }
            _ => {
                return Err(ComputationError::Operation {
                    function: function.name.clone(),
                });
            }
        };
        dependencies.push(dependent);
    }
    for output in &declaration.means {
        let position = ir
            .variables
            .iter()
            .position(|v| v.name == output.variable && v.value.is_number())
            .ok_or_else(invalid)?;
        if dependencies[position] {
            return Err(ComputationError::QuantileMean {
                function: function.name.clone(),
                variable: output.variable.clone(),
            });
        }
    }
    if declaration.quantiles.iter().any(|q| {
        !ir.variables
            .iter()
            .any(|v| v.name == q.variable && v.value.is_number())
    }) {
        return Err(invalid());
    }
    Ok(())
}

fn expression(expr: &Expr, ir: &semantic::Function, rust: bool) -> anyhow::Result<String> {
    let inputs = ir.inputs.iter().map(|i| i.name.clone()).collect::<Vec<_>>();
    if rust {
        Ok(crate::targets::rust::render_expression(
            expr,
            &inputs,
            &ir.variables,
        )?)
    } else {
        Ok(
            crate::render::c::expression(
                expr,
                &inputs,
                &ir.variables,
                crate::render::c::Dialect::C,
            )
            .to_string(),
        )
    }
}

pub(super) fn render(
    entry: &Entry,
    index: usize,
    contract: &Contract,
    rust: bool,
) -> anyhow::Result<String> {
    validate(entry, index, contract)?;
    let declaration = model(entry, index)?;
    let ir = entry.implementations[index].as_ref().unwrap();
    let id = contract.id;
    let nm = declaration.means.len();
    let nc = declaration.quantiles.len();
    let mut text = if rust {
        format!(
            "fn calculation_{id}(_ptfkit_model:&Euptf2Model, _ptfkit_inputs:&[f64], _ptfkit_probabilities:&[f64])->Result<Euptf2Prediction,ModelError>{{\nlet mut _ptfkit_means=vec![f64::NAN;{nm}];let mut _ptfkit_quantiles=vec![vec![f64::NAN;_ptfkit_probabilities.len()];{nc}];\n"
        )
    } else {
        format!(
            "PTFKIT_MODEL_INLINE ptfkit_model_status ptfkit_detail_qrf_calculation_{id}(const ptfkit_euptf2_model *_ptfkit_model,const double *_ptfkit_inputs,const double *_ptfkit_probabilities,size_t _ptfkit_nq,double *_ptfkit_means,double *_ptfkit_quantiles){{\n"
        )
    };
    for (i, input) in ir.inputs.iter().enumerate() {
        writeln!(
            text,
            "{} {}{}= _ptfkit_inputs[{i}];",
            if rust { "let" } else { "const double" },
            input.name,
            if rust { ":f64" } else { "" }
        )?;
    }
    for (i, variable) in ir.variables.iter().enumerate() {
        if matches!(variable.value, VariableValue::Qrf(_)) {
            if rust {
                writeln!(text, "let mut _ptfkit_cache{i}=(f64::NAN,Vec::new());")?;
            } else {
                writeln!(text, "double _ptfkit_mean{i}=NAN,_ptfkit_quantiles{i}[64];")?;
            }
        }
    }
    text.push_str(if rust {
        "for (_ptfkit_j,_) in _ptfkit_probabilities.iter().enumerate(){\n"
    } else {
        "for(size_t _ptfkit_j=0;_ptfkit_j<_ptfkit_nq;++_ptfkit_j){\n"
    });
    for (i, variable) in ir.variables.iter().enumerate() {
        let name = &variable.name;
        match &variable.value {
            VariableValue::Qrf(stats) => {
                let arguments = stats
                    .arguments
                    .iter()
                    .map(|a| expression(a, ir, rust))
                    .collect::<anyhow::Result<Vec<_>>>()?
                    .join(",");
                let component = stats.component;
                if rust {
                    writeln!(
                        text,
                        "if _ptfkit_j==0{{_ptfkit_cache{i}=_ptfkit_model.forests[{component}].statistics(&[{arguments}],_ptfkit_probabilities)?;}}\nstruct Summary{i}{{mean:f64,quantile:f64}}\nlet {name}=Summary{i}{{mean:_ptfkit_cache{i}.0,quantile:_ptfkit_cache{i}.1[_ptfkit_j]}};"
                    )?;
                } else {
                    let count = stats.arguments.len();
                    writeln!(
                        text,
                        "if(_ptfkit_j==0){{const double _ptfkit_arguments{i}[]={{{arguments}}};ptfkit_model_status _ptfkit_status=ptfkit_detail_qrf_statistics(_ptfkit_model->detail_forests[{component}],_ptfkit_arguments{i},{count},_ptfkit_probabilities,_ptfkit_nq,&_ptfkit_mean{i},_ptfkit_quantiles{i});if(_ptfkit_status!=PTFKIT_MODEL_OK)return _ptfkit_status;}}\nconst struct{{double mean,quantile;}}{name}={{_ptfkit_mean{i},_ptfkit_quantiles{i}[_ptfkit_j]}};"
                    )?;
                }
            }
            VariableValue::Expression(expr) => {
                writeln!(
                    text,
                    "{} {name}{}={};",
                    if rust { "let" } else { "const double" },
                    if rust { ":f64" } else { "" },
                    expression(expr, ir, rust)?
                )?;
            }
            _ => unreachable!("QRF operations were validated"),
        }
    }
    for (i, output) in declaration.means.iter().enumerate() {
        writeln!(
            text,
            "if{}{{_ptfkit_means[{i}]={};}}",
            if rust {
                " _ptfkit_j==0"
            } else {
                "(_ptfkit_j==0)"
            },
            output.variable
        )?;
    }
    for (i, output) in declaration.quantiles.iter().enumerate() {
        writeln!(
            text,
            "_ptfkit_quantiles[{}]={};",
            if rust {
                format!("{i}][_ptfkit_j")
            } else {
                format!("{i}*_ptfkit_nq+_ptfkit_j")
            },
            output.variable
        )?;
    }
    text.push_str(if rust {
        "}\nOk(Euptf2Prediction{mean:_ptfkit_means,quantiles:_ptfkit_quantiles,probabilities:_ptfkit_probabilities.to_vec()})}\n"
    } else {
        "}\nreturn PTFKIT_MODEL_OK;}\n"
    });
    Ok(text)
}
