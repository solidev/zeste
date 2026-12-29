//! `Input::insert`, `update` and `links`: what a body sent writes. A
//! creation writes each field sent, or its default; an update only the
//! fields sent, so that a `PATCH` leaves the others as they are; the
//! `m2m` fields are written in their link tables, after the row.

use proc_macro2::TokenStream;
use quote::quote;

use crate::input::InputDef;

/// `insert`: the model's `Insert`, each written field sent or defaulted.
pub(super) fn insert(def: &InputDef) -> TokenStream {
    let model = &def.model;
    let inserts = def.written().map(|field| {
        let (ident, ty, column) = (&field.ident, &field.value, &field.column);
        // The default is for creation only: an update that does not send
        // the field leaves the column as it is.
        let created = match &field.default {
            Some(expr) if field.nullable => quote! {
                self.#ident.clone().or_else(|| {
                    let value: #ty = ::core::convert::Into::into(#expr);
                    ::core::option::Option::Some(::core::option::Option::Some(value))
                })
            },
            Some(expr) => quote! {
                self.#ident.clone().or_else(|| {
                    let value: #ty = ::core::convert::Into::into(#expr);
                    ::core::option::Option::Some(value)
                })
            },
            None => quote!(self.#ident.clone()),
        };
        quote! {
            if let ::core::option::Option::Some(value) = #created {
                insert = insert.value(<#model>::#column(), value);
            }
        }
    });
    quote! {
        fn insert(&self) -> ::zeste::query::Insert<#model> {
            let mut insert = ::zeste::query::Insert::new();
            #(#inserts)*
            insert
        }
    }
}

/// `update`: the model's `Update`, each written field that was sent.
pub(super) fn update(def: &InputDef) -> TokenStream {
    let model = &def.model;
    let updates = def.written().map(|field| {
        let (ident, column) = (&field.ident, &field.column);
        quote! {
            if let ::core::option::Option::Some(value) = self.#ident.clone() {
                update = update.set(<#model>::#column(), value);
            }
        }
    });
    quote! {
        fn update(&self) -> ::zeste::query::Update<#model> {
            let mut update = ::zeste::query::Update::new();
            #(#updates)*
            update
        }
    }
}

/// `links`: each `m2m` field sent, its hop and the keys of its targets.
pub(super) fn links(def: &InputDef) -> TokenStream {
    let links = def.fields.iter().filter_map(|field| {
        let (hop, ident) = (field.m2m.as_ref()?, &field.ident);
        Some(quote! {
            if let ::core::option::Option::Some(ids) = &self.#ident {
                links.push(::zeste::api::input::link_ids(&#hop, ids));
            }
        })
    });
    quote! {
        #[allow(unused_mut)]
        fn links(&self) -> ::std::vec::Vec<::zeste::api::input::Links> {
            let mut links = ::std::vec::Vec::new();
            #(#links)*
            links
        }
    }
}
