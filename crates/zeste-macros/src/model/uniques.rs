//! The model's uniques as the variants of its `<Model>Unique`: its key,
//! each `#[column(unique)]`, each `#[unique(on(..))]` (a constraint or a
//! unique index, partial or not), in that order.
//!
//! A variant is named from its columns, camel-cased and joined
//! (`StorageIdKind`), or by `variant = …`. Two of one name are refused.
//! A unique on a column the model does not write (generated, read through
//! SQL) has no variant: an upsert could not give its value.

use proc_macro2::Span;
use quote::format_ident;
use syn::{Error, Ident, LitStr, Result};

use super::{ModelDef, camel};

/// One variant of `<Model>Unique`.
pub(super) struct UniqueVariant {
    pub(super) ident: Ident,
    pub(super) columns: Vec<String>,
    pub(super) condition: Option<LitStr>,
    /// Two NULLs are the same value in it (`nulls_not_distinct`).
    pub(super) nulls_equal: bool,
}

/// The variants, in order; two of one name are an error, at the model.
pub(super) fn variants(model: &ModelDef) -> Result<Vec<UniqueVariant>> {
    let pk = model.pk.value();
    let mut out = Vec::new();
    let single = model
        .columns
        .iter()
        .filter(|c| c.name == pk || c.schema.unique);
    for column in single {
        out.push(variant(None, vec![column.name.clone()], None, false));
    }
    for declared in &model.declared_uniques {
        out.push(variant(
            declared.variant.as_ref(),
            declared.columns.clone(),
            declared.condition.clone(),
            declared.nulls_not_distinct,
        ));
    }
    out.retain(|v| v.columns.iter().all(|c| written(model, c)));
    for (at, one) in out.iter().enumerate() {
        if out[..at].iter().any(|other| other.ident == one.ident) {
            return Err(Error::new(
                one.ident.span(),
                format!(
                    "two uniques of `{}` are the variant `{}Unique::{}`: name one with \
                     `variant = …`, #[unique(on(..), variant = …)]",
                    model.ident, model.ident, one.ident
                ),
            ));
        }
    }
    Ok(out)
}

/// A variant of these columns, named by `named` or by them.
fn variant(
    named: Option<&Ident>,
    columns: Vec<String>,
    condition: Option<LitStr>,
    nulls_equal: bool,
) -> UniqueVariant {
    let ident = match named {
        Some(ident) => ident.clone(),
        None => {
            let joined: String = columns.iter().map(|c| camel(c)).collect();
            format_ident!("{}", joined, span = Span::call_site())
        }
    };
    UniqueVariant {
        ident,
        columns,
        condition,
        nulls_equal,
    }
}

/// The model's object holds a value of `column` that a write gives:
/// the key, or a column neither generated nor read through SQL.
pub(super) fn written(model: &ModelDef, column: &str) -> bool {
    model.columns.iter().any(|c| {
        c.name == column
            && (c.name == model.pk.value()
                || (c.schema.generated.is_none() && c.schema.read.is_none()))
    })
}
