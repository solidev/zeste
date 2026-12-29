//! The mistakes a row's derive refuses once the whole row is read: a name
//! sent by two fields, for a row of a model; what a row without a model
//! cannot have (a nested row, a source, a name on the wire). Each is a
//! sentence at the field or attribute that is wrong, in the order they
//! are looked for.

use syn::{Error, Result};

use super::RowDef;

/// Two fields sent (not `hidden`) under one name on the wire.
pub(super) fn wire_names(row: &RowDef) -> Result<()> {
    let fields = &row.fields;
    for (i, field) in fields.iter().enumerate() {
        if !field.hidden
            && fields[..i]
                .iter()
                .any(|f| !f.hidden && f.json == field.json)
        {
            return Err(Error::new(
                field.ident.span(),
                format!("`{}` is the name of two fields on the wire", field.json),
            ));
        }
    }
    Ok(())
}

/// `#[row(cte)]`: its columns are given to `columns((…))`, so a field has
/// no `nested`, `from` or `expr`; it is not sent, so it has no `name`.
pub(super) fn without_model(row: &RowDef) -> Result<()> {
    let name = &row.ident;
    for field in &row.fields {
        if let Some(span) = field.nested_span {
            return Err(Error::new(
                span,
                "a row without a model nests no row: a nested row is read through its model's \
                 relations (`#[row(of = Model)]`)",
            ));
        }
        if let Some(span) = field.source_span {
            return Err(Error::new(
                span,
                format!(
                    "a row without a model has no `from` nor `expr`: its columns are given to \
                     `{name}::columns((…))`"
                ),
            ));
        }
        if let Some(span) = field.name_span {
            return Err(Error::new(
                span,
                "a row without a model is not sent, and has no name on the wire: derive \
                 serde's `Serialize` beside it, or give the row a model (`of = Model`)",
            ));
        }
    }
    Ok(())
}
