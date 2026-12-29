//! The code a message becomes: a `match` on the language's place over
//! texts written into the binary, a `format!` where values go.

use proc_macro2::{Ident, TokenStream};
use quote::quote;

use super::catalogues::Place;
use super::placeholders;
use super::resolve::{Arm, Resolved};

/// What each text is given as.
#[derive(Clone, Copy, PartialEq)]
pub enum Out {
    /// A `&'static str` (a message without values or plural).
    Literal,
    /// A `String`.
    Owned,
    /// A `Cow<'static, str>`, borrowed when the text has no value.
    Cow,
}

/// What a message's code needs besides its texts.
pub struct Names<'a> {
    /// Each value's name and the binding that holds a reference to it.
    pub values: &'a [(String, Ident)],
    /// The plural's count, a `u64` expression.
    pub count: Option<TokenStream>,
    /// How each text is given.
    pub out: Out,
}

/// `match index(lang) { 1 => …, 2 => …, _ => master }`, or `match
/// code(lang) { "fr" => …, _ => master }` for a library; `lang` a
/// reference to what says the language.
pub fn choose(resolved: &Resolved, lang: &TokenStream, names: &Names<'_>) -> TokenStream {
    let master = arm(&resolved.master, names);
    let tr = quote!(::zeste::query::translate::tr);
    let matched = match resolved.arms.is_empty() {
        true => quote!({ let _ = #lang; #master }),
        false => {
            let by_code = matches!(resolved.arms[0].0, Place::Code(_));
            let selector = match by_code {
                true => quote!(#tr::code(#lang)),
                false => quote!(#tr::index(#lang)),
            };
            let places = resolved.arms.iter().map(|(place, _)| match place {
                Place::Index(at) => quote!(#at),
                Place::Code(code) => quote!(#code),
            });
            let arms = resolved.arms.iter().map(|(_, a)| arm(a, names));
            quote!(match #selector { #(#places => #arms,)* _ => #master })
        }
    };
    match resolved.key {
        Some(key) => {
            let formats = resolved
                .master
                .texts()
                .iter()
                .flat_map(|t| placeholders::formats(t))
                .collect();
            replaced(Replaced { key, formats }, &master, &matched, lang, names)
        }
        None => matched,
    }
}

/// A library's text as the application may translate it: its key, and
/// each value's format in its master's text.
struct Replaced {
    key: u64,
    formats: Vec<(String, String)>,
}

/// A library's text: the application's translation of it first
/// (`locale/<library>/<code>.po`), else its own. Each value is given
/// formatted as the library's text formats it (`{n:>3}`): the
/// translation places it as it is.
fn replaced(
    library_text: Replaced,
    master: &TokenStream,
    matched: &TokenStream,
    lang: &TokenStream,
    names: &Names<'_>,
) -> TokenStream {
    let Replaced { key, formats } = library_text;
    let library = quote!(::zeste::query::translate::library);
    let values = names.values.iter().map(|(name, binding)| {
        let format = formats
            .iter()
            .find(|(n, _)| n == name)
            .map_or("", |(_, f)| f.as_str());
        match format.is_empty() {
            true => quote!((#name, #binding as &dyn ::core::fmt::Display)),
            false => {
                let spec = format!("{{:{format}}}");
                quote!((#name, &::std::format!(#spec, #binding) as &dyn ::core::fmt::Display))
            }
        }
    });
    let count = names.count.clone().unwrap_or_else(|| quote!(0u64));
    let render = quote!(text.render(&[#(#values),*], #count));
    let given = match names.out {
        Out::Literal => quote!(text.literal().unwrap_or(#master)),
        Out::Owned => render,
        Out::Cow => quote!(match text.literal() {
            ::core::option::Option::Some(t) => ::std::borrow::Cow::Borrowed(t),
            ::core::option::Option::None => ::std::borrow::Cow::Owned(#render),
        }),
    };
    let tr = quote!(::zeste::query::translate::tr);
    let theirs = quote!(#tr::translations(#lang));
    let code = quote!(#tr::code(#lang));
    quote!(match #library::replaced(#theirs, #key, #code) {
        ::core::option::Option::Some(text) => #given,
        ::core::option::Option::None => #matched,
    })
}

/// One language's text, or its forms chosen by the count.
fn arm(arm: &Arm, names: &Names<'_>) -> TokenStream {
    match arm {
        Arm::Text(text) => self::text(text, names),
        Arm::Forms(_, forms) if forms.len() == 1 => self::text(&forms[0], names),
        Arm::Forms(rule, forms) => {
            let rule: TokenStream = rule.to_rust().parse().expect("a plural rule in Rust");
            let count = names.count.clone().unwrap_or_else(|| quote!(0u64));
            let places = 0..forms.len() - 1;
            let texts: Vec<TokenStream> = forms.iter().map(|f| self::text(f, names)).collect();
            let (firsts, last) = texts.split_at(forms.len() - 1);
            quote!({
                let n: u64 = #count;
                match #rule { #(#places => #firsts,)* _ => #(#last)* }
            })
        }
    }
}

/// A text: a literal, or a `format!` of the values it names.
fn text(text: &str, names: &Names<'_>) -> TokenStream {
    let named = placeholders::names(text).unwrap_or_default();
    if named.is_empty() {
        let plain = placeholders::plain(text);
        return match names.out {
            Out::Literal => quote!(#plain),
            Out::Owned => quote!(::std::string::String::from(#plain)),
            Out::Cow => quote!(::std::borrow::Cow::Borrowed(#plain)),
        };
    }
    let args = names
        .values
        .iter()
        .filter(|(name, _)| named.contains(name))
        .map(|(name, binding)| {
            let name = quote::format_ident!("{name}");
            quote!(#name = #binding)
        });
    let formatted = quote!(::std::format!(#text, #(#args),*));
    match names.out {
        Out::Cow => quote!(::std::borrow::Cow::Owned(#formatted)),
        _ => formatted,
    }
}
