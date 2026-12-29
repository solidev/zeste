//! One field of a row into a [`Field`]: where its value comes from
//! (`from`, `expr`, `nested`, `skip`, or its own column), its name on the
//! wire, whether it is `hidden`. One source at most; a `hidden` field is
//! read (not `skip`) and has no name on the wire.

use proc_macro2::Span;
use syn::ext::IdentExt;
use syn::meta::ParseNestedMeta;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{Error, Ident, LitStr, Result, Token};

use super::{Field, Source};

/// Reads one field's `#[row(..)]`, and refuses what it cannot be.
pub(super) fn parse_field(field: &syn::Field) -> Result<Field> {
    let ident = field
        .ident
        .clone()
        .ok_or_else(|| Error::new(field.span(), "a row's fields are named"))?;
    let mut attrs = RowAttrs {
        source: Source::Column,
        source_span: None,
        nested_span: None,
        name: None,
        hidden: None,
    };
    for attr in field.attrs.iter().filter(|a| a.path().is_ident("row")) {
        attr.parse_nested_meta(|meta| attrs.key(&meta))?;
    }
    let RowAttrs {
        source,
        source_span,
        nested_span,
        name,
        hidden,
    } = attrs;
    if let Some(span) = hidden {
        if matches!(source, Source::Skip) {
            return Err(Error::new(
                span,
                "`hidden` is read and not sent, `skip` is not read: a field is one or the other",
            ));
        }
        if let Some(name) = &name {
            return Err(Error::new(
                name.span(),
                "a `hidden` field is not sent: it has no name on the wire",
            ));
        }
    }
    let name_span = name.as_ref().map(LitStr::span);
    let json = name
        .map(|n| n.value())
        .unwrap_or_else(|| ident.unraw().to_string());
    Ok(Field {
        ident,
        ty: field.ty.clone(),
        source,
        source_span,
        nested_span,
        json,
        name_span,
        hidden: hidden.is_some(),
        doc: crate::util::doc(&field.attrs),
    })
}

/// What a field's `#[row(..)]` says, as it is read.
struct RowAttrs {
    source: Source,
    source_span: Option<Span>,
    nested_span: Option<Span>,
    name: Option<LitStr>,
    /// Where `hidden` is written.
    hidden: Option<Span>,
}

impl RowAttrs {
    /// One key of `#[row(..)]`.
    fn key(&mut self, meta: &ParseNestedMeta) -> Result<()> {
        let is = |key: &str| meta.path.is_ident(key);
        let a_source = is("from") || is("nested") || is("expr") || is("skip");
        if a_source && !matches!(self.source, Source::Column) {
            return Err(
                meta.error("a field reads one column: `from`, `expr` or `skip`, not two of them")
            );
        }
        if is("from") || is("nested") {
            let value = meta.value()?;
            let path = Punctuated::<Ident, Token![.]>::parse_separated_nonempty_with(
                value,
                Ident::parse_any,
            )?;
            let path = path.into_iter().collect();
            if is("from") {
                self.source = Source::From(path);
                self.source_span = Some(meta.path.span());
            } else {
                self.source = Source::Nested(path);
                self.nested_span = Some(meta.path.span());
            }
        } else if is("expr") {
            self.source = Source::Expr(Box::new(meta.value()?.parse()?));
            self.source_span = Some(meta.path.span());
        } else if is("skip") {
            self.source = Source::Skip;
        } else if is("name") {
            self.name = Some(meta.value()?.parse()?);
        } else if is("hidden") {
            self.hidden = Some(meta.path.span());
        } else {
            return Err(meta.error(
                "expected `from = a.b`, `expr = …`, `nested = a.b`, `skip`, `hidden` or \
                 `name = \"…\"`",
            ));
        }
        Ok(())
    }
}
