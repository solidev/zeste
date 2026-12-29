//! `#[derive(FilterSet)]`: a struct of the filters a list takes from the
//! query string (`?station=…&code__in=…`), each an `Option` (`None` when
//! not sent) that narrows the model's query, a path compared with the
//! value or a function given both.
//!
//! [`expand`] parses, then writes:
//!
//! - `field.rs`: one field into a [`Filter`]: its `#[filter(..)]`, its
//!   names, its description, what it does with its value; every mistake
//!   of a field is told there, in the order it is read;
//! - `emit.rs`: `impl FilterSet` (the names, the reading, the filtering,
//!   the OpenAPI parameters) and `impl Parameters`.
//!
//! `#[filterset(refuse(a, b))]` names parameters the resource refuses:
//! sent with a value, each is a 400 that names it; the document says
//! them `deprecated`.

mod emit;
mod field;

use proc_macro2::TokenStream;
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Error, Expr, Fields, Ident, LitStr, Path, Result, Type};

/// `#[derive(FilterSet)]`: the struct parsed (with each filter's
/// mistakes), then its two impls written.
pub fn expand(input: DeriveInput) -> Result<TokenStream> {
    crate::dates::refuse_chrono(&input)?;
    let def = FilterSetDef::parse(&input)?;
    Ok(emit::all(&def))
}

/// A filterset, as its derive reads it.
struct FilterSetDef {
    /// The struct's name.
    ident: Ident,
    /// `#[filterset(model = …)]`: the model whose queries it filters.
    model: Path,
    /// `#[filterset(refuse(a, b))]`: parameters answered with a 400.
    refused: Vec<LitStr>,
    filters: Vec<Filter>,
}

/// One filter: a field and its `#[filter(..)]`.
struct Filter {
    ident: Ident,
    /// `T`, of the field's `Option<T>`: what is read from the query string.
    value: Type,
    /// The names it is read by: `name = "…"` (or the field's), then each
    /// `alias = "…"`.
    names: Vec<LitStr>,
    /// Its doc comment or `description = "…"`; for a filter on a path
    /// without either, what it keeps ("The objects whose `code` is this
    /// value.").
    description: Option<String>,
    target: Target,
}

/// What a filter does with its value.
enum Target {
    /// `path = …, lookup = …`: the path compared with the value (`eq`,
    /// `in_`…); `plain`: no lookup is said, so a key's prefix is read.
    Compare {
        path: Expr,
        call: TokenStream,
        plain: bool,
    },
    /// `lookup = under(Model, max_down = 2)`: the rows whose path is in
    /// the tree walk of `Model` from the value (`subtree`, `ancestry`),
    /// with its options (`.max_down(2)`).
    Tree {
        path: Expr,
        model: Path,
        walk: TokenStream,
        options: Vec<TokenStream>,
    },
    /// `method = function`: the query and the value handed to it, then the
    /// filterset (`filters`) and the request (`ctx`) when asked.
    Method {
        method: Path,
        filters: bool,
        ctx: bool,
    },
}

impl FilterSetDef {
    /// Reads the struct: a struct with named fields, a model, a filter per
    /// field.
    fn parse(input: &DeriveInput) -> Result<Self> {
        let Data::Struct(data) = &input.data else {
            return Err(Error::new(
                input.span(),
                "FilterSet can only be derived on a struct",
            ));
        };
        let Fields::Named(fields) = &data.fields else {
            return Err(Error::new(input.span(), "FilterSet needs named fields"));
        };
        let mut model: Option<Path> = None;
        let mut refused: Vec<LitStr> = Vec::new();
        for attr in input
            .attrs
            .iter()
            .filter(|a| a.path().is_ident("filterset"))
        {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("model") {
                    model = Some(meta.value()?.parse()?);
                    Ok(())
                } else if meta.path.is_ident("refuse") {
                    meta.parse_nested_meta(|name| {
                        let ident = name.path.require_ident()?;
                        refused.push(LitStr::new(&ident.to_string(), ident.span()));
                        Ok(())
                    })
                } else {
                    Err(meta.error("unknown key: expected `model` or `refuse(..)`"))
                }
            })?;
        }
        let model = model
            .ok_or_else(|| Error::new(input.ident.span(), "missing #[filterset(model = …)]"))?;
        let filters = fields
            .named
            .iter()
            .map(Filter::parse)
            .collect::<Result<Vec<_>>>()?;
        refused_once(&refused, &filters)?;
        Ok(FilterSetDef {
            ident: input.ident.clone(),
            model,
            refused,
            filters,
        })
    }
}

/// A refused name that is also a filter's (or refused twice) is a
/// mistake: told at the name.
fn refused_once(refused: &[LitStr], filters: &[Filter]) -> Result<()> {
    for (at, name) in refused.iter().enumerate() {
        let value = name.value();
        let twice = refused[..at].iter().any(|other| other.value() == value);
        let read = filters
            .iter()
            .any(|f| f.names.iter().any(|n| n.value() == value));
        if twice || read {
            return Err(Error::new(
                name.span(),
                format!(
                    "`{value}` is refused and read: a parameter is either a filter or refused, once"
                ),
            ));
        }
    }
    Ok(())
}
