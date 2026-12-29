//! What is checked when the application compiles, against another
//! serializer: a nested field's `impl Nests`, which a path of a resource's
//! `hide(..)` follows into the child, and a `const` assertion per name of
//! its `fields(..)` and `allow(..)` (a name the child does not have would
//! be ignored otherwise, so it is refused at that name). And `GROUPS`, the
//! groups the fields' `readable(group(..))` name, which `dbcheck`
//! compares with the groups there are.

use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};

use super::api;
use crate::serializer::{Field, Kind, SerializerDef};

/// The checks of every nested field, in order.
pub(super) fn nests(serializer: &SerializerDef) -> TokenStream {
    let checks = serializer
        .fields
        .iter()
        .map(|field| nested(serializer, field));
    quote!(#(#checks)*)
}

/// A nested field's `impl Nests`, then the check of each name it gives its
/// child.
fn nested(serializer: &SerializerDef, field: &Field) -> TokenStream {
    let (Kind::Nested { named, .. }, Some((child, _))) = (&field.kind, field.child()) else {
        return TokenStream::new();
    };
    let (api, name, json) = (api(), &serializer.ident, field.json());
    let child_name = quote!(#child).to_string().replace(' ', "");
    let names = named.iter().map(|(key, name, span)| {
        let message =
            format!("`{key}(..)` of `{json}` names `{name}`: {child_name} has no such field");
        quote_spanned! {*span=>
            const _: () = ::core::assert!(
                #api::fields::has_field(<#child as #api::Serializer>::FIELDS, #name),
                #message
            );
        }
    });
    quote! {
        impl #api::fields::Nests<{ #api::fields::nested_key(#json) }> for #name {
            type Child = #child;
        }
        #(#names)*
    }
}

/// `GROUPS`: the groups the fields' `readable(group(..))` name, in order.
pub(super) fn groups(serializer: &SerializerDef) -> Vec<&syn::Expr> {
    serializer
        .fields
        .iter()
        .filter_map(|field| field.selection.readable.as_ref())
        .flat_map(|readable| readable.groups.iter())
        .collect()
}
