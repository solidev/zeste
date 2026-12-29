//! zeste's translations (zeste's feature `translate`, book:
//! "Translations"): `tr!`, `#[derive(Translate)]` and
//! `#[derive(HasLanguage)]`.
//!
//! A crate's translations are `locale/<code>.po` beside its `Cargo.toml`
//! ([`catalogues`]). A call is read ([`args`]) into a [`message`], looked
//! up in each language's file and checked ([`resolve`]), and written as a
//! `match` over the texts ([`emit`]): nothing is read when the program
//! runs.

mod args;
mod catalogue;
mod catalogues;
mod derive;
mod emit;
mod has_language;
mod labels;
mod libraries;
mod message;
mod placeholders;
mod resolve;

use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote};

pub use catalogue::{Item as CatalogueItem, catalogue};
pub use derive::derive as derive_translate;
pub use has_language::derive as derive_has_language;
pub use labels::{Label, label_in};
pub use libraries::libraries;

use crate::metadata;
use catalogues::Catalogues;
use emit::{Names, Out};
use message::Message;

/// `tr!(lang, ..)`.
pub fn tr(input: TokenStream) -> syn::Result<TokenStream> {
    let call: args::Call = syn::parse2(input)?;
    let message = &call.message;
    let (tracked, body) = expand(message, Out::Literal, &quote!(__tr_lang))?;
    let lang = &call.lang;
    let lets = message.values.iter().map(|v| {
        let (binding, expr) = (binding(&v.name), &v.expr);
        quote!(let #binding = &(#expr);)
    });
    Ok(quote!({
        #tracked
        let __tr_lang = &(#lang);
        #(#lets)*
        #body
    }))
}

/// The code of a message whose values are bound to `binding(name)`: the
/// files to track, and the `match` on the language `lang` (a reference to
/// what says it) says. `out` is how a message without values is given (a
/// `&'static str`, a `Cow`).
pub fn expand(
    message: &Message,
    out: Out,
    lang: &TokenStream,
) -> syn::Result<(TokenStream, TokenStream)> {
    let catalogues = Catalogues::of_crate().map_err(|why| syn::Error::new(message.span, why))?;
    let count = message.count()?.map(|v| {
        let (private, binding) = (private(), binding(&v.name));
        quote!(#private::count(#binding))
    });
    let resolved = resolve::resolve(message, &catalogues)?;
    let values: Vec<(String, Ident)> = message
        .values
        .iter()
        .map(|v| (v.name.to_string(), binding(&v.name)))
        .collect();
    let out = match (out, values.is_empty() && !message.is_plural()) {
        (Out::Literal, false) => Out::Owned,
        (out, _) => out,
    };
    let names = Names {
        values: &values,
        count,
        out,
    };
    let tracked = catalogues.tracked.iter().map(|p| metadata::tracked(p));
    Ok((quote!(#(#tracked)*), emit::choose(&resolved, lang, &names)))
}

/// The binding that holds a reference to the value `name`.
pub fn binding(name: &Ident) -> Ident {
    format_ident!("__tr_{}", name)
}

/// What the expansions call: `zeste::query::translate::tr` (below every crate
/// that translates, zeste's own among them).
fn private() -> TokenStream {
    quote!(::zeste::query::translate::tr)
}
