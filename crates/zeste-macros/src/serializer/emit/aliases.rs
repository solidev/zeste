//! `ALIASES`: the names a request may give for several fields at once
//! (`alias(..)`), or for every field of a prefix (`prefix(..)`); the
//! field set reads them when it resolves `fields` and `include`.
//! `check.rs` made sure each brings fields of the struct.

use proc_macro2::TokenStream;
use quote::quote;
use syn::ext::IdentExt;

use super::api;
use crate::serializer::SerializerDef;

/// The `ALIASES` entries, in the order written.
pub(super) fn aliases(serializer: &SerializerDef) -> Vec<TokenStream> {
    let api = api();
    let alias = |alias: &crate::serializer::AliasDef| {
        let name = alias.name.unraw().to_string();
        let brings = alias.brings.iter().map(|field| field.unraw().to_string());
        match alias.prefix {
            true => quote!(#api::Alias::prefix(#name, &[#(#brings),*])),
            false => quote!(#api::Alias::name(#name, &[#(#brings),*])),
        }
    };
    serializer.args.aliases.iter().map(alias).collect()
}
