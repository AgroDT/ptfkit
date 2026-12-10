//! Resolve raw QRF summaries in the ordinary expression scope.

use super::*;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Statistics {
    pub(crate) component: usize,
    pub(crate) arguments: Vec<Expr>,
}

#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
pub(crate) enum QrfErrorKind {
    #[error("QRF requires numeric input arguments")]
    Arguments,
    #[error(transparent)]
    Expression(#[from] formula::ParseError),
}

pub(super) fn compile(
    raw: &RawFunction,
    invocation: &crate::model::RawQrfStatistics,
    scope: &BTreeMap<String, Binding>,
    variable_names: &BTreeMap<&str, usize>,
    index: usize,
) -> Result<(Statistics, ValueType), Box<Error>> {
    let error = |kind| {
        Error::in_function(
            raw,
            &invocation.implementation_path,
            Span { start: 0, end: 0 },
            SemanticErrorKind::Qrf(kind),
        )
    };
    if invocation.invocation.arguments.is_empty() {
        return Err(error(QrfErrorKind::Arguments));
    }
    let arguments = invocation
        .invocation
        .arguments
        .iter()
        .enumerate()
        .map(|(i, source)| {
            let path = format!("{}.arguments[{i}]", invocation.implementation_path);
            let expression =
                formula::parse(&path, source).map_err(|e| error(QrfErrorKind::Expression(e)))?;
            compile_expression(
                raw,
                &RawExpression {
                    implementation_path: path,
                    source_location: SourceLocation { line: 1, column: 1 },
                    expression,
                },
                scope,
                variable_names,
                index,
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((
        Statistics {
            component: invocation.invocation.component,
            arguments,
        },
        ValueType::Record(RecordType {
            name: format!("QrfStatistics{index}"),
            fields: vec!["mean".into(), "quantile".into()],
        }),
    ))
}
