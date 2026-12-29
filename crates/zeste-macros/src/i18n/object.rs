//! A translated field's accessors on the object: `title(langs)`,
//! `title_only(lang)`, and with statuses `title_with(langs, accept)`.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};

use super::Translated;
use super::emit::same_list;

/// The accessors of `field`, and the hidden reading of one language's
/// column by its place (`None` when it has no text, or a status
/// `accept` refuses).
pub fn accessors(field: &Translated, codes: &[String], status: bool) -> TokenStream {
    let name = &field.name;
    let (only, with) = (format_ident!("{name}_only"), format_ident!("{name}_with"));
    let at = format_ident!("__zeste_i18n_{name}");
    let read_with = format_ident!("__zeste_i18n_{name}_with");
    let arms = arms(field, codes, status);
    let check = same_list(codes);
    let (read, fallback, found) = shapes(field, codes);
    let (lang, langs) = (
        quote!(L: ::zeste::i18n::Language),
        quote!(langs: impl ::core::convert::Into<::zeste::i18n::Langs<L>>),
    );
    let accept = quote!(::zeste::i18n::Accept);
    let (rule, with_fn) = match status {
        true => (quote!(::zeste::i18n::accept()), {
            let doc = format!(
                "`{name}` in the first of `langs` whose translation's status `accept` accepts."
            );
            quote! {
                #[doc = #doc]
                pub fn #with<#lang>(&self, #langs, accept: #accept) -> #read {
                    self.#read_with(langs, accept)
                }
            }
        }),
        false => (quote!(#accept::any()), quote!()),
    };
    let doc = doc(name, status);
    let only_doc =
        format!("`{name}` in `lang` alone, whatever its status: `None` without a text there.");
    quote! {
        #[doc = #doc]
        pub fn #name<#lang>(&self, #langs) -> #read {
            self.#read_with(langs, #rule)
        }

        #with_fn

        #[doc = #only_doc]
        pub fn #only<#lang>(&self, lang: L) -> ::core::option::Option<&str> {
            #check
            self.#at(lang.index(), #accept::any())
        }

        #[doc(hidden)]
        fn #read_with<#lang>(&self, #langs, accept: #accept) -> #read {
            #check
            for at in langs.into().indexes() {
                if let ::core::option::Option::Some(text) = self.#at(at, accept) {
                    return #found;
                }
            }
            #fallback
        }

        #[doc(hidden)]
        #[allow(unused_variables)]
        fn #at(&self, at: usize, accept: #accept) -> ::core::option::Option<&str> {
            match at {
                #(#arms)*
                _ => ::core::option::Option::None,
            }
        }
    }
}

/// One arm per language: its column, read when its status is accepted.
fn arms(field: &Translated, codes: &[String], status: bool) -> Vec<TokenStream> {
    let name = &field.name;
    codes
        .iter()
        .enumerate()
        .map(|(i, code)| {
            let column = format_ident!("{name}_{code}");
            let statuses = format_ident!("i18n_{code}");
            match (i, field.optional, status) {
                (0, false, _) => quote!(#i => ::core::option::Option::Some(self.#column.as_str()),),
                (0, true, _) | (_, _, false) => quote!(#i => self.#column.as_deref(),),
                (_, _, true) => quote!(#i => self.#column.as_deref().filter(|_| {
                    accept.accepts(self.#statuses.0.#name.as_ref().map(|entry| entry.status))
                }),),
            }
        })
        .collect()
}

/// What the accessor gives (`&str`, or `Option<&str>` for an optional
/// field), its value without a text, and a text found.
fn shapes(field: &Translated, codes: &[String]) -> (TokenStream, TokenStream, TokenStream) {
    let master = format_ident!("{}_{}", field.name, codes[0]);
    match field.optional {
        false => (quote!(&str), quote!(self.#master.as_str()), quote!(text)),
        true => (
            quote!(::core::option::Option<&str>),
            quote!(::core::option::Option::None),
            quote!(::core::option::Option::Some(text)),
        ),
    }
}

fn doc(name: &syn::Ident, status: bool) -> String {
    let rule = match status {
        true => format!(
            " A translation is read when the application's rule accepts its status \
             (`zeste::i18n::accept()`); `{name}_with` takes another."
        ),
        false => String::new(),
    };
    format!(
        "`{name}` in the first of `langs` that has a text, the master's last \
         (`{name}_only` reads one language, without falling back).{rule}"
    )
}
