//! `#[zeste::json]`: serde's derives (through zeste's serde, so that the
//! crate needs no dependency of its own), `JsonSchema` and `JsonPaths`,
//! written above the item. What the paths cannot follow is said first,
//! alone: the other derives would refuse it in their own words.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{DeriveInput, Error, Result};

/// The item, with its derives.
pub fn attribute(args: TokenStream, item: TokenStream) -> Result<TokenStream> {
    if !args.is_empty() {
        return Err(Error::new_spanned(
            args,
            "`#[zeste::json]` takes no argument: serde's attributes go on the item",
        ));
    }
    let input: DeriveInput = syn::parse2(item.clone())?;
    let serde = quote!(::zeste::__private::serde);
    let derives = quote! {
        #[derive(#serde::Serialize, #serde::Deserialize)]
        #[serde(crate = "::zeste::__private::serde")]
    };
    if let Err(error) = super::derive(&input) {
        let error = error.into_compile_error();
        // `JsonSchema` too: its helper (`#[schema(..)]`) is then known.
        return Ok(quote!(#error #derives #[derive(::zeste::JsonSchema)] #item));
    }
    Ok(quote! {
        #derives
        #[derive(::zeste::JsonSchema, ::zeste::JsonPaths)]
        #item
    })
}
