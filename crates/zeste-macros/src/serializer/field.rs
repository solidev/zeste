//! One field of a serializer: its attribute (`#[field]`, `#[nested]`,
//! `#[annotated]`, `#[m2m_ids]`, `#[computed]`, or none: a column of the
//! same name) read into a [`Field`] of its [`Kind`]; a nested field's in
//! `field/nested.rs`, the longest.
//!
//! Called by `def.rs` for each field, in order; the keys every kind
//! shares (its selection) are read by `args.rs`. When a field has several
//! of these attributes, the last one says its kind.

mod nested;

use syn::ext::IdentExt;
use syn::meta::ParseNestedMeta;
use syn::spanned::Spanned;
use syn::{Attribute, Error, Expr, Ident, Path, Result, Token};

use super::{Field, Kind, Selection};
use crate::util::inner;

/// Reads one field: its type (an `Option`), its attributes, its doc
/// comment.
pub(super) fn parse_field(field: &syn::Field) -> Result<Field> {
    let ident = field.ident.clone().expect("named field");
    let Some(ty) = inner(&field.ty, "Option") else {
        return Err(Error::new(
            field.ty.span(),
            "a serializer field is an Option: None when the field is not selected",
        ));
    };
    let mut selection = Selection::default();
    let mut kind = None;
    let mut reads: Option<Vec<Path>> = None;
    for attr in &field.attrs {
        let path = attr.path();
        kind = Some(if path.is_ident("field") {
            column(attr, &ident, &mut selection)?
        } else if path.is_ident("nested") {
            nested::parse(attr, &ident, ty, &mut selection)?
        } else if path.is_ident("annotated") {
            annotated(attr, &ident, &mut selection, &mut reads)?
        } else if path.is_ident("m2m_ids") {
            m2m_ids(attr, &mut selection)?
        } else if path.is_ident("computed") {
            computed(attr, &mut selection, &mut reads)?
        } else {
            continue;
        });
    }
    Ok(Field {
        doc: crate::util::doc(&field.attrs),
        kind: kind.unwrap_or(Kind::Column {
            column: ident.clone(),
            with: None,
        }),
        ident,
        ty: ty.clone(),
        selection,
        reads,
    })
}

/// The row field a key is read from when the attribute names none: `id`.
fn default_from(ident: &Ident) -> Ident {
    Ident::new("id", ident.span())
}

/// `#[field(column = …, with = function, …)]`: a column of the model.
fn column(attr: &Attribute, ident: &Ident, selection: &mut Selection) -> Result<Kind> {
    let mut column = ident.clone();
    let mut with = None;
    attr.parse_nested_meta(|meta| {
        if selection.parse(&meta)? {
        } else if meta.path.is_ident("column") {
            column = meta.value()?.call(Ident::parse_any)?;
        } else if meta.path.is_ident("with") {
            with = Some(meta.value()?.parse::<Path>()?);
        } else {
            return Err(meta.error(
                "unknown key: expected `name`, `column`, `with`, `mandatory`, \
                 `on_request`, `default_with`, `skip_null` or `implies(..)`",
            ));
        }
        Ok(())
    })?;
    Ok(Kind::Column { column, with })
}

/// `#[annotated(expr = …, from = …, with = function, reads(..), …)]`: an
/// SQL expression evaluated for the rows of a page.
fn annotated(
    attr: &Attribute,
    ident: &Ident,
    selection: &mut Selection,
    reads: &mut Option<Vec<Path>>,
) -> Result<Kind> {
    let (mut expr, mut from, mut with) = (None, default_from(ident), None);
    attr.parse_nested_meta(|meta| {
        if selection.parse(&meta)? {
        } else if meta.path.is_ident("expr") {
            expr = Some(meta.value()?.parse::<Expr>()?);
        } else if meta.path.is_ident("from") {
            from = meta.value()?.parse()?;
        } else if meta.path.is_ident("with") {
            with = Some(meta.value()?.parse::<Path>()?);
        } else if meta.path.is_ident("reads") {
            *reads = Some(parse_reads(&meta)?);
        } else {
            return Err(meta.error(
                "unknown key: expected `expr`, `from`, `with`, `reads(..)`, `name`, \
                 `mandatory`, `on_request`, `default_with`, `skip_null` or `implies(..)`",
            ));
        }
        Ok(())
    })?;
    Ok(Kind::Annotated {
        expr: expr.ok_or_else(|| Error::new(attr.span(), "missing `expr`"))?,
        from,
        with,
    })
}

/// `#[m2m_ids(hop = …, key = …, link_order, query = …, …)]`: the ids at
/// the other end of a many-to-many relation.
fn m2m_ids(attr: &Attribute, selection: &mut Selection) -> Result<Kind> {
    let (mut hop, mut key, mut link_order, mut query) = (None, None, false, None);
    attr.parse_nested_meta(|meta| {
        if selection.parse(&meta)? {
        } else if meta.path.is_ident("link_order") {
            link_order = true;
        } else if meta.path.is_ident("query") {
            query = Some(meta.value()?.parse::<Expr>()?);
        } else if meta.path.is_ident("hop") {
            hop = Some(meta.value()?.parse::<Path>()?);
        } else if meta.path.is_ident("key") {
            key = Some(meta.value()?.parse::<Ident>()?);
        } else {
            return Err(meta.error(
                "unknown key: expected `hop`, `key`, `link_order`, `query`, `name`, `mandatory`, `on_request`, `default_with`, `skip_null` or `implies(..)`",
            ));
        }
        Ok(())
    })?;
    Ok(Kind::M2mIds {
        hop: hop.ok_or_else(|| {
            Error::new(
                attr.span(),
                "missing `hop`: the m2m relation's (`MODEL_RELATION`)",
            )
        })?,
        key: key.unwrap_or_else(|| Ident::new("id", attr.span())),
        link_order,
        query: match query {
            Some(query) if link_order => {
                return Err(Error::new(
                    query.span(),
                    "`query` and `link_order` say two orders: the ids come in the \
                     query's order, or in the order the links were made",
                ));
            }
            query => query,
        },
    })
}

/// `#[computed(loader = function, key = …, optional, reads(..), …)]`: a
/// value a function loads for the rows of a page.
fn computed(
    attr: &Attribute,
    selection: &mut Selection,
    reads: &mut Option<Vec<Path>>,
) -> Result<Kind> {
    let (mut loader, mut key, mut optional) = (None, None, false);
    let mut levels: Option<Path> = None;
    attr.parse_nested_meta(|meta| {
        if selection.parse(&meta)? {
        } else if meta.path.is_ident("optional") {
            optional = true;
        } else if meta.path.is_ident("loader") {
            let path = meta.value()?.parse::<Path>()?;
            loader = Some(quote::quote!(#path));
        } else if meta.path.is_ident("levels") {
            let model = meta.value()?.parse::<Path>()?;
            loader = Some(quote::quote!(::zeste::api::grants::__levels::<#model>));
            levels = Some(model);
        } else if meta.path.is_ident("key") || (levels.is_some() && meta.path.is_ident("by")) {
            // `by`: the levels of the row's container, by the row's key to
            // it (`levels = Folder, by = folder_id`), the same as `key`.
            key = Some(meta.value()?.parse::<Ident>()?);
        } else if meta.path.is_ident("reads") {
            *reads = Some(parse_reads(&meta)?);
        } else {
            return Err(meta.error(
                "unknown key: expected `loader`, `levels` (then `by`), `key`, `optional`, `reads(..)`, `name`, \
                 `mandatory`, `on_request`, `default_with`, `skip_null` or `implies(..)`",
            ));
        }
        Ok(())
    })?;
    let missing = |what| Error::new(attr.span(), format!("missing `{what}`"));
    // The levels of an object are by its key, `id` unless said.
    let key = match (&levels, key) {
        (Some(_), None) => Some(Ident::new("id", attr.span())),
        (_, key) => key,
    };
    Ok(Kind::Computed {
        loader: loader.ok_or_else(|| missing("loader"))?,
        key: key.ok_or_else(|| missing("key"))?,
        levels,
        optional,
    })
}

/// `reads(Model, …)`.
fn parse_reads(meta: &ParseNestedMeta) -> Result<Vec<Path>> {
    let content;
    syn::parenthesized!(content in meta.input);
    Ok(content
        .parse_terminated(Path::parse_mod_style, Token![,])?
        .into_iter()
        .collect())
}
