//! `Serializer::columns`, the columns of the model a selection reads
//! (the key, and each selected field's column), so that a list reads no
//! other; and `Serializer::build`, a row and what was loaded for its page
//! into the output, each field `None` when it is not selected.

use proc_macro2::TokenStream;
use quote::quote;
use syn::ext::IdentExt;

use super::{api, loaded_name, nested};
use crate::serializer::{Field, Kind, SerializerDef, Source};

/// `Serializer::columns`.
pub(super) fn columns(serializer: &SerializerDef) -> TokenStream {
    let (api, model) = (api(), &serializer.model);
    let columns = serializer.fields.iter().map(|field| {
        let json = field.json();
        let read = read_column(field).unraw().to_string();
        quote! {
            if fields.has(#json) && !columns.contains(&#read) {
                columns.push(#read);
            }
        }
    });
    quote! {
        fn columns(
            fields: &#api::FieldSet,
        ) -> ::core::option::Option<::std::vec::Vec<&'static str>> {
            let mut columns = ::std::vec![<#model as ::zeste::query::Model>::PK];
            #(#columns)*
            ::core::option::Option::Some(columns)
        }
    }
}

/// The column of the model a field reads from the row: its column, or the
/// key its loaded value is found by.
fn read_column(field: &Field) -> &syn::Ident {
    match &field.kind {
        Kind::Column { column, .. } => column,
        Kind::Annotated { from, .. } => from,
        Kind::Computed { key, .. } => key,
        Kind::M2mIds { key, .. } => key,
        Kind::Nested {
            source: Source::One { key, .. },
            ..
        } => key,
        Kind::Nested { from, .. } => from,
    }
}

/// `Serializer::build`: each loaded field taken from `loaded`, then the
/// output.
pub(super) fn build(serializer: &SerializerDef) -> TokenStream {
    let (api, name, model) = (api(), &serializer.ident, &serializer.model);
    let loaded_name = loaded_name(serializer);
    let relations = serializer.fields.iter().map(relation);
    let values = serializer.fields.iter().map(value);
    quote! {
        #[allow(unused_variables)]
        fn build(row: #model, loaded: &mut #loaded_name, fields: &#api::FieldSet) -> Self {
            #(#relations)*
            #name { #(#values),* }
        }
    }
}

/// A loaded field's value for the row, `None` when it is not selected.
fn relation(field: &Field) -> TokenStream {
    let (api, ident, json) = (api(), &field.ident, field.json());
    let found = |key: &syn::Ident| quote!(#api::Key::key(&row.#key).and_then(|key| loaded.#ident.get(&key).cloned()));
    match &field.kind {
        Kind::Column { .. } => TokenStream::new(),
        // Absent when the expression does not exist for this request.
        Kind::Annotated { from, .. } => quote! {
            let #ident = fields
                .has(#json)
                .then(|| loaded.#ident.as_ref()?.get(&row.#from).cloned())
                .flatten();
        },
        Kind::M2mIds { key, .. } => {
            let value = found(key);
            quote!(let #ident = fields.has(#json).then(|| { #value.unwrap_or_default() });)
        }
        Kind::Computed { key, optional, .. } => {
            let value = found(key);
            match optional {
                true => quote!(let #ident = fields.has(#json).then(|| #value).flatten();),
                false => {
                    quote!(let #ident = fields.has(#json).then(|| #value.unwrap_or_default());)
                }
            }
        }
        Kind::Nested { source, from, .. } => nested_relation(field, source, from),
    }
}

/// A nested field's rows for the row: a list's taken out, a foreign key's
/// target cloned (several rows of a page can share one).
fn nested_relation(field: &Field, source: &Source, from: &syn::Ident) -> TokenStream {
    let (api, ident, json) = (api(), &field.ident, field.json());
    let Some((child, nullable)) = field.child() else {
        return TokenStream::new();
    };
    let Source::One { key, via } = source else {
        return quote! {
            let #ident = fields
                .has(#json)
                .then(|| loaded.#ident.remove(&row.#from).unwrap_or_default());
        };
    };
    let pointed = nested::pointed(child, via);
    let lookup = quote! {
        #api::Key::key(&row.#key).and_then(|key| {
            loaded.#ident
                .get(&#api::nested::IntoKey::<#pointed>::into_key(key))
                .cloned()
        })
    };
    match nullable {
        true => quote!(let #ident = fields.has(#json).then(|| #lookup);),
        false => quote!(let #ident = fields.has(#json).then(|| #lookup).flatten();),
    }
}

/// The field in the output: a column read from the row (through `with`),
/// or the value taken from `loaded`.
fn value(field: &Field) -> TokenStream {
    let (ident, json) = (&field.ident, field.json());
    match &field.kind {
        Kind::Column { column, with: None } => {
            quote!(#ident: fields.has(#json).then_some(row.#column))
        }
        Kind::Column {
            column,
            with: Some(with),
        } => quote!(#ident: fields.has(#json).then(|| #with(row.#column))),
        _ => quote!(#ident),
    }
}
