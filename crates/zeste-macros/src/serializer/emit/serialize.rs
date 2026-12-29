//! `Serialize`: the output written, each selected field by its JSON name
//! (a key with its model's prefix, `"stor_10"`); an unselected field is
//! left out, not sent as null, and so is a null value with `skip_null`.

use proc_macro2::TokenStream;
use quote::quote;

use super::{api, key_prefix, null_check};
use crate::serializer::{Field, SerializerDef};

/// `impl Serialize`.
pub(super) fn serialize(serializer: &SerializerDef) -> TokenStream {
    let name = &serializer.ident;
    let serde = quote!(::zeste::__private::serde);
    let entries = (serializer.fields.iter()).map(|field| entry(serializer, field));
    quote! {
        impl #serde::Serialize for #name {
            fn serialize<S: #serde::Serializer>(
                &self,
                serializer: S,
            ) -> ::core::result::Result<S::Ok, S::Error> {
                use #serde::ser::SerializeMap as _;
                let mut map = serializer.serialize_map(::core::option::Option::None)?;
                #(#entries)*
                map.end()
            }
        }
    }
}

/// A field's entry in the map, when it is selected (and not a null left
/// out).
fn entry(serializer: &SerializerDef, field: &Field) -> TokenStream {
    let (api, ident, json) = (api(), &field.ident, field.json());
    let key_prefix = key_prefix(serializer, field);
    let entry = quote! {{
        const PREFIX: ::core::option::Option<&'static str> = #key_prefix;
        match PREFIX {
            ::core::option::Option::Some(prefix) => {
                map.serialize_entry(#json, &#api::keys::Prefixed(prefix, value))?
            }
            ::core::option::Option::None => map.serialize_entry(#json, value)?,
        }
    }};
    match null_check(serializer, field) {
        Some(check) => quote! {
            if let ::core::option::Option::Some(value) = &self.#ident {
                if !(#check) {
                    #entry
                }
            }
        },
        None => quote! {
            if let ::core::option::Option::Some(value) = &self.#ident {
                #entry
            }
        },
    }
}
