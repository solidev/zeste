//! `Deserialize`: an answer read back (a test's typed call), each field by
//! its JSON name, a key without its prefix; an absent field is `None` (not
//! sent: not selected, or a null `skip_null` left out), a key the output
//! does not have refused. Bound on each field's type: an output with a
//! field that cannot be read is not `Deserialize`.

use proc_macro2::TokenStream;
use quote::quote;

use super::{api, key_prefix};
use crate::serializer::{Field, SerializerDef};

/// `impl Deserialize`.
pub(super) fn deserialize(serializer: &SerializerDef) -> TokenStream {
    let name = &serializer.ident;
    let serde = quote!(::zeste::__private::serde);
    let fields = &serializer.fields;
    let read_bounds = fields.iter().map(|field| {
        let read_ty = &field.ty;
        quote!(#read_ty: #serde::Deserialize<'de>)
    });
    let read_idents = fields.iter().map(|field| &field.ident);
    let reads_back = fields.iter().map(|field| read_back(serializer, field));
    let read_list = read_list(serializer);
    quote! {
        impl<'de> #serde::Deserialize<'de> for #name
        where
            #(#read_bounds,)*
        {
            fn deserialize<D: #serde::Deserializer<'de>>(
                deserializer: D,
            ) -> ::core::result::Result<Self, D::Error> {
                let map = <::zeste::__private::serde_json::Map<
                    ::std::string::String,
                    ::zeste::__private::serde_json::Value,
                > as #serde::Deserialize>::deserialize(deserializer)?;
                let mut out = #name { #(#read_idents: ::core::option::Option::None),* };
                for (key, value) in map {
                    match key.as_str() {
                        #(#reads_back)*
                        other => {
                            return ::core::result::Result::Err(
                                <D::Error as #serde::de::Error>::custom(::std::format!(
                                    "`{}` has no field `{other}` (it has {})",
                                    ::core::stringify!(#name),
                                    #read_list,
                                )),
                            );
                        }
                    }
                }
                ::core::result::Result::Ok(out)
            }
        }
    }
}

/// A field's arm: the value in the `Option`, its prefix stripped for a
/// key.
fn read_back(serializer: &SerializerDef, field: &Field) -> TokenStream {
    let (api, name, ident, json) = (api(), &serializer.ident, &field.ident, field.json());
    let serde = quote!(::zeste::__private::serde);
    let (key_prefix, read_ty) = (key_prefix(serializer, field), &field.ty);
    quote! {
        #json => {
            const PREFIX: ::core::option::Option<&'static str> = #key_prefix;
            out.#ident = ::core::option::Option::Some(
                #api::keys::read_back::<#read_ty>(PREFIX, value).map_err(|error| {
                    <D::Error as #serde::de::Error>::custom(::std::format!(
                        "`{}.{}`: {error}", ::core::stringify!(#name), #json
                    ))
                })?,
            );
        }
    }
}

/// The fields' JSON names, for the error of a key it has not.
fn read_list(serializer: &SerializerDef) -> String {
    match serializer.fields.is_empty() {
        true => "no field".to_owned(),
        false => (serializer.fields.iter())
            .map(|field| format!("`{}`", field.json()))
            .collect::<Vec<_>>()
            .join(", "),
    }
}
