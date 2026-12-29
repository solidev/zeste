//! The annotations' part of `load`: the expressions of the selected
//! `#[annotated]` fields, read together in one query for the page's rows
//! (`Annotations`), each into its field's map, by the key of the first
//! annotation's `from`.
//!
//! An expression may depend on the request (`ctx` is in scope); one that
//! does not exist for this request is not read, and its field is absent.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Expr, Path};

use super::api;
use crate::serializer::{Field, Kind, SerializerDef};

/// The annotations' query and its reading, when the serializer has any.
pub(super) fn load(serializer: &SerializerDef) -> Option<TokenStream> {
    let key = serializer
        .fields
        .iter()
        .find_map(|field| match &field.kind {
            Kind::Annotated { from, .. } => Some(from),
            _ => None,
        })?;
    let (api, model) = (api(), &serializer.model);
    let annotated = || {
        serializer
            .fields
            .iter()
            .filter_map(|field| match &field.kind {
                Kind::Annotated { expr, with, .. } => Some((field, expr, with)),
                _ => None,
            })
    };
    let slots = annotated().map(|(field, expr, with)| slot(field, expr, with));
    let reads = annotated().map(|(field, _, with)| read(field, with));
    Some(quote! {
        let mut annotations = #api::nested::Annotations::<#model>::new();
        #(#slots)*
        let annotated = annotations
            .load(ctx, rows.iter().map(|row| ::core::clone::Clone::clone(&row.#key)).collect())
            .await?;
        #(#reads)*
    })
}

/// The field's place in the query, `None` when it is not selected or its
/// expression does not exist for this request.
fn slot(field: &Field, expr: &Expr, with: &Option<Path>) -> TokenStream {
    let (api, ty, json) = (api(), &field.ty, field.json());
    let slot = format_ident!("__slot_{}", field.ident);
    // Without `with`, the value is read as the field's type; with it, as the
    // type the function takes.
    let read = match with {
        None => quote!(#ty),
        Some(_) => quote!(_),
    };
    quote! {
        let #slot = if fields.has(#json)
            && let ::core::option::Option::Some(expr) =
                #api::nested::IntoAnnotation::<#read>::into_annotation(#expr)
        {
            ::core::option::Option::Some(annotations.push(expr))
        } else {
            ::core::option::Option::None
        };
    }
}

/// The field's values read from the query, through its `with`.
fn read(field: &Field, with: &Option<Path>) -> TokenStream {
    let ident = &field.ident;
    let slot = format_ident!("__slot_{}", ident);
    let convert = with.as_ref().map(|with| {
        quote! {
            let values = values
                .into_iter()
                .map(|(key, value)| (key, #with(value)))
                .collect();
        }
    });
    quote! {
        if let ::core::option::Option::Some(slot) = &#slot {
            let values = annotated.column(slot)?;
            #convert
            loaded.#ident = ::core::option::Option::Some(values);
        }
    }
}
