//! The `…Loaded` struct and `Serializer::load`, which fills it: what a page
//! needs beside its rows, read once for all of them (a nested field's
//! rows, the ids of a many-to-many relation, a computed value, the
//! annotations), each in a map by the key its rows are found by, so that
//! `build` makes a row's output without a query of its own.
//!
//! A field not selected is not loaded. A nested field's load is written by
//! `nested.rs`, the annotations' by `annotations.rs`.

use proc_macro2::TokenStream;
use quote::quote;

use super::{annotations, api, loaded_name, nested};
use crate::serializer::{Field, Kind, SerializerDef, Source};

/// The `…Loaded` struct: a map per field that is loaded for a page.
pub(super) fn loaded(serializer: &SerializerDef) -> TokenStream {
    let (name, vis) = (&serializer.ident, &serializer.vis);
    let loaded_name = loaded_name(serializer);
    let loaded_fields = serializer
        .fields
        .iter()
        .filter_map(|field| loaded_field(serializer, field));
    let loaded_doc = format!("What `{name}` batch-loads for a page.");
    quote! {
        #[doc = #loaded_doc]
        #[derive(Default)]
        #vis struct #loaded_name {
            #(#loaded_fields,)*
        }
    }
}

/// A field's map in the `…Loaded` struct, by the key its rows are found
/// by: an annotation's in an `Option` (absent when the expression does not
/// exist for the request).
fn loaded_field(serializer: &SerializerDef, field: &Field) -> Option<TokenStream> {
    let (ident, ty, model) = (&field.ident, &field.ty, &serializer.model);
    let by_key = |key: &syn::Ident| crate::util::key_column_type(model, &key.to_string());
    Some(match &field.kind {
        Kind::Column { .. } => return None,
        Kind::Annotated { from, .. } => {
            let by_key = by_key(from);
            quote!(#ident: ::core::option::Option<::std::collections::HashMap<#by_key, #ty>>)
        }
        Kind::M2mIds { key, .. } | Kind::Computed { key, .. } => {
            let by_key = by_key(key);
            quote!(#ident: ::std::collections::HashMap<#by_key, #ty>)
        }
        Kind::Nested { source, .. } => {
            let (child, _) = field.child()?;
            match source {
                // Keyed by this model's key: a reverse relation's rows
                // point to it; a many-to-many's are integers.
                Source::Many { .. } | Source::M2m { .. } => {
                    let by_key = quote!(::zeste::query::KeyOf<#model>);
                    quote!(#ident: ::std::collections::HashMap<#by_key, ::std::vec::Vec<#child>>)
                }
                Source::One { via, .. } => {
                    let pointed = nested::pointed(child, via);
                    quote!(#ident: ::std::collections::HashMap<#pointed, #child>)
                }
            }
        }
    })
}

/// `Serializer::load`: what the selected fields need, for a page's rows.
pub(super) fn load(serializer: &SerializerDef) -> TokenStream {
    let (api, model) = (api(), &serializer.model);
    let loaded_name = loaded_name(serializer);
    let loads = serializer
        .fields
        .iter()
        .filter_map(|field| field_load(serializer, field));
    let annotations = annotations::load(serializer);
    quote! {
        #[allow(unused_mut, unused_variables)]
        async fn load(
            ctx: &#api::Ctx,
            rows: &[#model],
            fields: &#api::FieldSet,
        ) -> ::core::result::Result<#loaded_name, #api::ApiError> {
            let mut loaded = #loaded_name::default();
            #(#loads)*
            #annotations
            ::core::result::Result::Ok(loaded)
        }
    }
}

/// A field's load, apart from an annotation's (read with the others, in
/// one query).
fn field_load(serializer: &SerializerDef, field: &Field) -> Option<TokenStream> {
    let (api, ident, json) = (api(), &field.ident, field.json());
    let keys = |key: &syn::Ident| {
        let by_key = crate::util::key_column_type(&serializer.model, &key.to_string());
        quote! {
            let keys: ::std::vec::Vec<#by_key> =
                rows.iter().filter_map(|row| #api::Key::key(&row.#key)).collect();
        }
    };
    let (keys, load) = match &field.kind {
        Kind::Column { .. } | Kind::Annotated { .. } => return None,
        Kind::M2mIds {
            hop,
            key,
            link_order,
            query,
        } => (
            keys(key),
            match query {
                Some(query) => quote!(ctx.db.load_m2m_ids_in(#query, &#hop, keys).await?),
                None => quote!(ctx.db.load_m2m_ids(&#hop, keys, #link_order).await?),
            },
        ),
        Kind::Computed { loader, key, .. } => (keys(key), quote!(#loader(ctx, keys).await?)),
        Kind::Nested { .. } => return nested::load(serializer, field),
    };
    Some(quote! {
        if fields.has(#json) {
            #keys
            loaded.#ident = #load;
        }
    })
}
