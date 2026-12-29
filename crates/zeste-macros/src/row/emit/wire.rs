//! `Serialize` and `Deserialize`: the row on the wire, a map of its fields
//! sent by their names (`#[row(name = "…")]`), a key with its model's
//! prefix (`"stor_10"`), as `#[derive(Serializer)]` sends one. Read back
//! (a test's typed call), each key without its prefix, and a name the row
//! does not have refused. A `hidden` field is read from the query and not
//! sent; a row with one is not read back.

use proc_macro2::TokenStream;
use quote::quote;

use crate::row::RowDef;

/// `Deserialize`, for a row without a `hidden` field: each field sent,
/// by its name, its key without its prefix.
pub(super) fn deserialize(row: &RowDef) -> TokenStream {
    if row.fields.iter().any(|f| f.hidden) {
        return TokenStream::new();
    }
    let (name, api) = (&row.ident, quote!(::zeste::api));
    let (serde, json_) = (
        quote!(::zeste::__private::serde),
        quote!(::zeste::__private::serde_json),
    );
    let back_bounds = row.fields.iter().map(|field| {
        let ty = &field.ty;
        quote!(#ty: #serde::Deserialize<'de>)
    });
    let backs = row.fields.iter().enumerate().map(|(i, field)| {
        let (ident, ty, json) = (&field.ident, &field.ty, &field.json);
        quote! {
            #ident: {
                let value = map.remove(#json).unwrap_or(#json_::Value::Null);
                #api::keys::read_back::<#ty>(prefixes.get(#i).copied().flatten(), value).map_err(
                    |error| {
                        <D::Error as #serde::de::Error>::custom(::std::format!(
                            "`{}.{}`: {error}",
                            ::core::stringify!(#name),
                            #json
                        ))
                    },
                )?
            }
        }
    });
    quote! {
        impl<'de> #serde::Deserialize<'de> for #name
        where
            #(#back_bounds,)*
        {
            fn deserialize<D: #serde::Deserializer<'de>>(
                deserializer: D,
            ) -> ::core::result::Result<Self, D::Error> {
                let mut map = <#json_::Map<::std::string::String, #json_::Value>
                    as #serde::Deserialize>::deserialize(deserializer)?;
                let prefixes = #name::__key_prefixes();
                let read = #name { #(#backs),* };
                if let ::core::option::Option::Some(key) = map.keys().next() {
                    return ::core::result::Result::Err(
                        <D::Error as #serde::de::Error>::custom(::std::format!(
                            "`{}` has no field `{key}`",
                            ::core::stringify!(#name)
                        )),
                    );
                }
                ::core::result::Result::Ok(read)
            }
        }
    }
}

/// `Serialize`: a map of the fields sent, a key with its prefix (the
/// prefixes built once, on the first row sent).
pub(super) fn serialize(row: &RowDef) -> TokenStream {
    let (name, api, serde) = (
        &row.ident,
        quote!(::zeste::api),
        quote!(::zeste::__private::serde),
    );
    let count = row.sent().count();
    let entries = row
        .fields
        .iter()
        .enumerate()
        .filter(|(_, f)| !f.hidden)
        .map(|(i, field)| {
            let (ident, json) = (&field.ident, &field.json);
            quote! {
                match prefixes.get(#i).copied().flatten() {
                    ::core::option::Option::Some(prefix) => {
                        map.serialize_entry(#json, &#api::keys::Prefixed(prefix, &self.#ident))?
                    }
                    ::core::option::Option::None => map.serialize_entry(#json, &self.#ident)?,
                }
            }
        });
    quote! {
        impl #serde::Serialize for #name {
            fn serialize<S: #serde::Serializer>(
                &self,
                serializer: S,
            ) -> ::core::result::Result<S::Ok, S::Error> {
                use #serde::ser::SerializeMap as _;
                static PREFIXES: ::std::sync::OnceLock<
                    ::std::vec::Vec<::core::option::Option<&'static str>>,
                > = ::std::sync::OnceLock::new();
                let prefixes = PREFIXES.get_or_init(#name::__key_prefixes);
                let mut map = serializer.serialize_map(::core::option::Option::Some(#count))?;
                #(#entries)*
                map.end()
            }
        }
    }
}
