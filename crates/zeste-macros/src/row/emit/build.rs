//! The select list and the reading of a row: each column is built once
//! (`__built`: its key's prefix taken, then held to its field's type by
//! `read_as`, an item of the select list), and read back by `FromRow` from
//! where it starts. Both walk the fields in their order, so the list and
//! the reading cannot drift apart. A nested row's columns are another
//! row's, written from the path to it (`zeste::db::nested`): its width is
//! its own type's, so where a column starts is a sum of tokens.

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{Expr, Ident, Path, Type};

use crate::row::{Field, RowDef, Source};
use crate::util::inner;

/// `impl Row`: `columns()` (the select list on a query of the model),
/// `columns_at` (the same from a path), `__key_prefixes` (each field's
/// prefix, which its wire form and schema read), and `__built`, which
/// builds them all once.
pub(super) fn inherent(row: &RowDef, model: &Path) -> TokenStream {
    let (name, q, path) = (&row.ident, quote!(::zeste::query), format_ident!("__path"));
    let count = row.sent().count();
    let builds = row.fields.iter().map(|field| build(field, &path));
    let columns_doc = format!(
        "The columns of a `{name}`, in its fields' order: selected on a query of \
         `{model}`, they make its rows `{name}`s.",
        model = quote!(#model).to_string().replace(' ', ""),
    );
    quote! {
        impl #name {
            #[doc = #columns_doc]
            pub fn columns() -> #q::RowColumns<#name> {
                Self::columns_at(<#model as #q::Navigable>::at::<#q::NotNull>(
                    #q::Prefix::root::<#model>(),
                ))
            }

            /// The same columns, written from a path to the model.
            #[doc(hidden)]
            pub fn columns_at(
                #path: <#model as #q::Navigable>::Path<#q::NotNull>,
            ) -> #q::RowColumns<#name> {
                #q::RowColumns::__new(Self::__built(#path).0)
            }

            /// The prefix each field's key is sent with, in the fields'
            /// order.
            #[doc(hidden)]
            pub fn __key_prefixes() -> ::std::vec::Vec<::core::option::Option<&'static str>> {
                Self::__built(<#model as #q::Navigable>::at::<#q::NotNull>(
                    #q::Prefix::root::<#model>(),
                ))
                .1
            }

            /// Each read field's column, as an item of the select list, and
            /// each field's prefix: built once.
            #[doc(hidden)]
            #[allow(unused_variables, unused_mut)]
            fn __built(
                #path: <#model as #q::Navigable>::Path<#q::NotNull>,
            ) -> (
                ::std::vec::Vec<#q::SelectItem>,
                ::std::vec::Vec<::core::option::Option<&'static str>>,
            ) {
                let mut items = ::std::vec::Vec::with_capacity(
                    <#name as ::zeste::db::NestedRow>::WIDTH,
                );
                let mut prefixes = ::std::vec::Vec::with_capacity(#count);
                #(#builds)*
                (items, prefixes)
            }
        }
    }
}

/// `NestedRow`: the row's width, and its columns from a prefix, for a row
/// that nests it.
pub(super) fn nested_row(row: &RowDef, model: &Path) -> TokenStream {
    let (name, q) = (&row.ident, quote!(::zeste::query));
    let width = layout(row).1;
    quote! {
        impl ::zeste::db::NestedRow for #name {
            const WIDTH: usize = #width;
            fn __items_at(prefix: #q::Prefix) -> ::std::vec::Vec<#q::SelectItem> {
                Self::__built(<#model as #q::Navigable>::at::<#q::NotNull>(prefix)).0
            }
        }
    }
}

/// `FromRow`: each field read from where its columns start; a `skip`
/// field is its `Default`.
pub(super) fn from_row(row: &RowDef) -> TokenStream {
    let name = &row.ident;
    let reads = row.fields.iter().zip(layout(row).0).map(|(field, start)| {
        let (ident, ty) = (&field.ident, &field.ty);
        if let Some(nested) = Nested::of(field) {
            let (row, read) = (nested.row, nested.read);
            quote!(#ident: ::zeste::db::nested::#read::<#row>(row, start + #start)?)
        } else if matches!(field.source, Source::Skip) {
            quote!(#ident: ::core::default::Default::default())
        } else {
            quote!(#ident: ::zeste::db::get::<#ty>(row, start + #start)?)
        }
    });
    quote! {
        impl ::zeste::db::FromRow for #name {
            #[allow(unused_variables)]
            fn from_row(
                row: &::zeste::db::Row,
                start: usize,
            ) -> ::core::result::Result<Self, ::zeste::db::Error> {
                ::core::result::Result::Ok(#name { #(#reads),* })
            }
        }
    }
}

/// One field's part of `__built`: its column (or a nested row's) pushed
/// to the select list, with its prefix; a field not read, its prefix
/// alone (none).
fn build(field: &Field, path: &Ident) -> TokenStream {
    let ty = &field.ty;
    if let Some(Nested {
        at,
        span,
        row,
        columns,
        ..
    }) = Nested::of(field)
    {
        let check = quote_spanned!(span=> ::zeste::db::nested::#columns::<#row, _>(#at));
        quote! {
            items.extend(#check);
            prefixes.push(::core::option::Option::None);
        }
    } else if let Some((column, span)) = column(field, path) {
        let check = quote_spanned!(span=> ::zeste::query::row::read_as::<#ty, _>(#column));
        quote! {
            let (item, prefix) = #check;
            items.push(item);
            prefixes.push(prefix);
        }
    } else {
        quote!(prefixes.push(::core::option::Option::None);)
    }
}

/// Where each field's columns start, then the row's width: `0usize`, plus
/// one per column, plus a nested row's width.
fn layout(row: &RowDef) -> (Vec<TokenStream>, TokenStream) {
    let mut offset = quote!(0usize);
    let starts = row
        .fields
        .iter()
        .map(|field| {
            let start = offset.clone();
            if let Some(Nested { row, optional, .. }) = Nested::of(field) {
                offset = quote!(#offset + ::zeste::db::nested::width::<#row>(#optional));
            } else if !matches!(field.source, Source::Skip) {
                offset = quote!(#offset + 1);
            }
            start
        })
        .collect();
    (starts, offset)
}

/// A read field's column, written from `path` (the model's path struct),
/// and the span its mistakes are told at: the field's name, or its
/// attribute. `None` for a field not read, or a nested row.
fn column(field: &Field, path: &Ident) -> Option<(TokenStream, Span)> {
    match &field.source {
        Source::Column => {
            let ident = &field.ident;
            Some((quote_spanned!(ident.span()=> #path.#ident()), ident.span()))
        }
        Source::From(segments) => {
            let calls = segments.iter().map(|s| quote_spanned!(s.span()=> .#s()));
            let span = segments.first().map_or(field.ident.span(), Ident::span);
            Some((quote!(#path #(#calls)*), span))
        }
        // A closure on the model's path: called with the one the columns
        // are written from.
        Source::Expr(expr) if matches!(**expr, Expr::Closure(_)) => Some((
            quote!(::zeste::query::row::from_path(&#path, #expr)),
            expr.span(),
        )),
        Source::Expr(expr) => Some((quote!(#expr), expr.span())),
        Source::Skip | Source::Nested(_) => None,
    }
}

/// A nested row (`nested = region.parent`): the path to it, its type,
/// and whether it may be missing (an `Option`, behind a nullable key).
struct Nested<'a> {
    /// The path, from `__path`, spanned at the attribute's path.
    at: TokenStream,
    span: Span,
    row: &'a Type,
    optional: bool,
    /// `columns` or `columns_or_none`, spanned at the path: what a path
    /// that may lead nowhere, or to many rows, is told at.
    columns: Ident,
    /// `read` or `read_or_none`.
    read: TokenStream,
}

impl<'a> Nested<'a> {
    /// The field's nested row, if it is one.
    fn of(field: &'a Field) -> Option<Self> {
        let Source::Nested(segments) = &field.source else {
            return None;
        };
        let calls = segments.iter().map(|s| quote_spanned!(s.span()=> .#s()));
        let span = segments.first().map_or(field.ident.span(), Ident::span);
        // The path's start too: the whole path is the attribute's.
        let start = Ident::new("__path", span);
        let (row, optional) = match inner(&field.ty, "Option") {
            Some(row) => (row, true),
            None => (&field.ty, false),
        };
        let (columns, read) = if optional {
            (Ident::new("columns_or_none", span), quote!(read_or_none))
        } else {
            (Ident::new("columns", span), quote!(read))
        };
        Some(Nested {
            at: quote!(#start #(#calls)*),
            span,
            row,
            optional,
            columns,
            read,
        })
    }
}
