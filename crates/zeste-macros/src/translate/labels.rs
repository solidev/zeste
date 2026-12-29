//! Choices' labels translated (`#[derive(TextChoices)]` with zeste's
//! feature `translate`): each label is a text of the crate's catalogue,
//! and `label_in(lang)` gives it in a language, checked as `tr!` is.
//!
//! The code names `::zeste::query` only (the trait's `label_in` and
//! `HasLanguage` are there), never `::zeste::translate`: a derive does not
//! know whether the crate's `zeste` has the feature, and `zeste-query`'s
//! `i18n` is on whenever this crate's `translate` is.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Ident, LitStr};

use super::emit::Out;
use super::message::{Key, Message};

/// A choice whose label is translated.
pub struct Label<'a> {
    /// Its variant.
    pub ident: &'a Ident,
    /// Its label, the master's text.
    pub label: &'a str,
    /// `ctx = ".."`, when the choice says one.
    pub context: Option<&'a LitStr>,
}

/// `fn label_in(&self, lang) -> &str` of `impl TextChoices`: each
/// choice's label in the language `lang` says; a value kept by the
/// `other` variant is its own label. Nothing when the crate has no
/// languages (`label()`'s default stays).
pub fn label_in(
    name: &Ident,
    labels: &[Label<'_>],
    other: Option<&Ident>,
) -> syn::Result<TokenStream> {
    if super::catalogues::Catalogues::of_crate().is_err() && !has_locale() {
        return Ok(TokenStream::new());
    }
    let lang = quote!(__tr_lang);
    let mut tracked = TokenStream::new();
    let mut arms = Vec::new();
    for label in labels {
        let message = Message {
            context: label.context.cloned(),
            key: Key::Text {
                singular: LitStr::new(label.label, label.ident.span()),
                plural: None,
            },
            values: Vec::new(),
            span: label.context.map_or(label.ident.span(), LitStr::span),
            count: None,
            fields: false,
        };
        let (files, body) = super::expand(&message, Out::Literal, &lang)?;
        tracked = files;
        let ident = label.ident;
        arms.push(quote!(#name::#ident => #body,));
    }
    let other = other.map(|other| quote!(#name::#other(value) => value.as_str(),));
    let q = quote!(::zeste::query);
    Ok(quote! {
        fn label_in(&self, lang: impl #q::translate::HasLanguage) -> &str {
            #tracked
            let __tr_lang = &lang;
            match self { #(#arms)* #other }
        }
    })
}

/// Whether the crate being built has a `locale/` folder: a crate that
/// translates, whose missing languages are a mistake to say.
fn has_locale() -> bool {
    let dir = std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default();
    std::path::Path::new(&dir).join("locale").is_dir()
}
