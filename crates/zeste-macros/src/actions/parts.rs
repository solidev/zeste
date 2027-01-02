//! `parts(scans = "files", note = "text")` on an action that reads
//! `Uploads`: the parts of its form, by name and kind (`file`, `files`,
//! `text`, `texts`), what the OpenAPI document says of its body; or
//! `parts(*)`, any part.

use proc_macro2::TokenStream;
use quote::quote;
use syn::ext::IdentExt;
use syn::{Error, LitStr, Result};

/// The parts an action names.
#[derive(Clone)]
pub enum Parts {
    /// `parts(*)`.
    Any,
    /// Each by its name and kind, in order.
    Named(Vec<(String, Kind)>),
}

/// What a part holds.
#[derive(Clone, Copy)]
pub enum Kind {
    File,
    Files,
    Text,
    Texts,
}

/// Reads `parts(..)`.
pub fn parse(meta: &syn::meta::ParseNestedMeta) -> Result<Parts> {
    let content;
    syn::parenthesized!(content in meta.input);
    if content.peek(syn::Token![*]) {
        content.parse::<syn::Token![*]>()?;
        return Ok(Parts::Any);
    }
    let mut named = Vec::new();
    while !content.is_empty() {
        let ident: syn::Ident = content.parse()?;
        content.parse::<syn::Token![=]>()?;
        let kind: LitStr = content.parse()?;
        let kind = match kind.value().as_str() {
            "file" => Kind::File,
            "files" => Kind::Files,
            "text" => Kind::Text,
            "texts" => Kind::Texts,
            other => {
                return Err(Error::new(
                    kind.span(),
                    format!(
                        "a part is \"file\", \"files\", \"text\" or \"texts\", not \"{other}\""
                    ),
                ));
            }
        };
        let name = ident.unraw().to_string();
        if named.iter().any(|(n, _)| *n == name) {
            return Err(Error::new(
                ident.span(),
                format!("the part `{name}` is named twice"),
            ));
        }
        named.push((name, kind));
        if content.is_empty() {
            break;
        }
        content.parse::<syn::Token![,]>()?;
    }
    if named.is_empty() {
        return Err(meta.error(
            "`parts(..)` names the parts, `parts(scans = \"files\")`, or takes any, `parts(*)`",
        ));
    }
    Ok(Parts::Named(named))
}

/// The parts as the code written has them: `zeste::api::Parts`.
pub fn tokens(parts: &Parts) -> TokenStream {
    let api = quote!(::zeste::api);
    match parts {
        Parts::Any => quote!(#api::Parts::Any),
        Parts::Named(named) => {
            let parts = named.iter().map(|(name, kind)| {
                let kind = match kind {
                    Kind::File => quote!(File),
                    Kind::Files => quote!(Files),
                    Kind::Text => quote!(Text),
                    Kind::Texts => quote!(Texts),
                };
                quote!(#api::FormPart { name: #name, kind: #api::PartKind::#kind })
            });
            quote!(#api::Parts::Named(&[#(#parts),*]))
        }
    }
}
