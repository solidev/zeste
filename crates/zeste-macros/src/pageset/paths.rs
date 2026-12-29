//! A page set's paths: `path = "livres"`, the same in every language, or
//! `path(En = "books", Fr = "livres")`, one per language of the set's
//! `lang` (a language not named is served at the master's path, which
//! `zeste check` warns of).

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::meta::ParseNestedMeta;
use syn::{Error, Ident, LitStr, Result};

/// The paths of a page of the set.
pub(crate) enum Paths {
    /// `path = "livres"`.
    Same(LitStr),
    /// `path(En = "books", Fr = "livres")`: a language's variant, its path.
    Each(Vec<(Ident, LitStr)>),
}

impl Paths {
    /// `path = "…"` or `path(Lang = "…", ..)`.
    pub(crate) fn parse(meta: &ParseNestedMeta) -> Result<Paths> {
        if meta.input.peek(syn::Token![=]) {
            return Ok(Paths::Same(meta.value()?.parse()?));
        }
        let mut each = Vec::new();
        meta.parse_nested_meta(|item| {
            let lang = item.path.get_ident().cloned().ok_or_else(|| {
                item.error("a language's variant: `path(En = \"books\", Fr = \"livres\")`")
            })?;
            each.push((lang, item.value()?.parse()?));
            Ok(())
        })?;
        if each.is_empty() {
            return Err(meta.error("a path per language: `path(En = \"books\", Fr = \"livres\")`"));
        }
        Ok(Paths::Each(each))
    }

    /// A path of its own, the same in every language (a form's default).
    pub(crate) fn same(path: &str) -> Paths {
        Paths::Same(LitStr::new(path, Span::call_site()))
    }

    /// The first path it names: what the set's name is made of when it
    /// says none (`livres` names `livres:list`).
    pub(crate) fn first(&self) -> String {
        match self {
            Paths::Same(path) => path.value(),
            Paths::Each(each) => each[0].1.value(),
        }
    }

    /// An `Option<&'static str>` of the path in `lang` (a variable of the
    /// set's language): `None` in a language not named.
    pub(crate) fn tokens(&self, lang: Option<&syn::Type>) -> Result<TokenStream> {
        let each = match self {
            Paths::Same(path) => return Ok(quote!(Some(#path))),
            Paths::Each(each) => each,
        };
        let Some(lang_type) = lang else {
            return Err(Error::new(
                each[0].0.span(),
                "a path per language needs the set's languages: `#[pages(lang = Lang, ..)]`",
            ));
        };
        let arms = each
            .iter()
            .map(|(variant, path)| quote!(#lang_type::#variant => Some(#path),));
        Ok(quote! {
            match lang {
                #(#arms)*
                #[allow(unreachable_patterns)]
                _ => None,
            }
        })
    }
}
