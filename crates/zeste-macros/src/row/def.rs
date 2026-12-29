//! The struct into a [`RowDef`]: a struct with named fields and no type
//! parameters, its `#[row(..)]` (`of = Model` or `cte`), its fields
//! (`field.rs`). The fields are read before the struct's attribute is
//! held to one of the two, so a field's mistake is told first.

use proc_macro2::Span;
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Error, Path, Result};

use super::RowDef;
use super::field::parse_field;

impl RowDef {
    /// Reads the struct, its attribute and its fields.
    pub(super) fn parse(input: &DeriveInput) -> Result<Self> {
        let name = &input.ident;
        if !input.generics.params.is_empty() {
            return Err(Error::new_spanned(
                &input.generics,
                "a row has no type parameters: it reads the rows of one model's queries",
            ));
        }
        let Data::Struct(data) = &input.data else {
            return Err(Error::new(
                name.span(),
                "a row is a struct with named fields, one per column",
            ));
        };
        let syn::Fields::Named(named) = &data.fields else {
            return Err(Error::new(
                name.span(),
                "a row is a struct with named fields, one per column",
            ));
        };
        let (model, cte) = row_args(input)?;
        let fields = named.named.iter().map(parse_field).collect::<Result<_>>()?;
        Ok(RowDef {
            ident: name.clone(),
            vis: input.vis.clone(),
            doc: crate::util::doc(&input.attrs),
            model: of(name, model, cte)?,
            fields,
        })
    }
}

/// `#[row(of = Model)]`, `#[row(cte)]`: the model, and where `cte` is
/// written.
fn row_args(input: &DeriveInput) -> Result<(Option<Path>, Option<Span>)> {
    let mut model: Option<Path> = None;
    let mut cte: Option<Span> = None;
    for attr in input.attrs.iter().filter(|a| a.path().is_ident("row")) {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("of") {
                model = Some(meta.value()?.parse()?);
                Ok(())
            } else if meta.path.is_ident("cte") {
                cte = Some(meta.path.span());
                Ok(())
            } else {
                Err(meta.error("expected `of = Model`, or `cte` for a row without a model"))
            }
        })?;
    }
    Ok((model, cte))
}

/// The row's model, `None` for a row without one: one of the two is said.
fn of(name: &syn::Ident, model: Option<Path>, cte: Option<Span>) -> Result<Option<Path>> {
    match (model, cte) {
        (Some(_), Some(span)) => Err(Error::new(
            span,
            "a row reads a model's queries (`of = Model`) or describes a CTE's columns \
             (`cte`), not both",
        )),
        (None, Some(_)) => Ok(None),
        (Some(model), None) => Ok(Some(model)),
        (None, None) => Err(Error::new(
            name.span(),
            "a row says the model of the queries it reads: `#[row(of = Model)]`; a CTE's \
             columns without a model: `#[row(cte)]`",
        )),
    }
}
