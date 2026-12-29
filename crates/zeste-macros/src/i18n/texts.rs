//! A translated field as an expression: `Model::i18n().title(langs)`, and
//! with statuses `title_with(langs, accept)`.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};

use super::Translated;
use super::emit::same_list;

/// `title(langs)` on `Model::i18n()`: the columns along the languages, in
/// a `COALESCE`, each but the master's read when its status is accepted.
pub fn expression(
    model: &syn::Ident,
    field: &Translated,
    codes: &[String],
    status: bool,
) -> TokenStream {
    let name = &field.name;
    let (with, read_with, at) = (
        format_ident!("{name}_with"),
        format_ident!("__zeste_i18n_{name}_with"),
        format_ident!("__zeste_i18n_{name}_at"),
    );
    let order = format_ident!("__zeste_i18n_{name}_order");
    let plain = arms(model, field, codes, false);
    let q = quote!(::zeste::query);
    let arms = arms(model, field, codes, status);
    let null = match field.optional {
        false => quote!(#q::NotNull),
        true => quote!(#q::Null),
    };
    let check = same_list(codes);
    let (lang, langs) = (
        quote!(L: ::zeste::i18n::Language),
        quote!(langs: impl ::core::convert::Into<::zeste::i18n::Langs<L>>),
    );
    let read = quote!(#q::Typed<::std::string::String, #null>);
    let (rule, with_fn) = match status {
        true => (
            quote!(::zeste::i18n::accept()),
            quote! {
                #[doc = "The same, the translations read when `accept` accepts their status."]
                pub fn #with<#lang>(&self, #langs, accept: ::zeste::i18n::Accept) -> #read {
                    self.#read_with(langs, accept)
                }
            },
        ),
        false => (quote!(::zeste::i18n::Accept::any()), quote!()),
    };
    let doc = doc(name, codes, status);
    quote! {
        #[doc = #doc]
        pub fn #name<#lang>(&self, #langs) -> #read {
            self.#read_with(langs, #rule)
        }

        #with_fn

        #[doc(hidden)]
        #[allow(unused_variables)]
        pub fn #at(&self, at: &[usize]) -> #read {
            let accept = #rule;
            let columns = at.iter().map(|at| match at {
                #(#arms)*
                _ => ::core::unreachable!("a language of the list"),
            }).collect();
            #q::i18n::first_text(columns)
        }

        #[doc(hidden)]
        pub fn #order(&self, at: &[usize]) -> #read {
            let columns = at.iter().map(|at| match at {
                #(#plain)*
                _ => ::core::unreachable!("a language of the list"),
            }).collect();
            #q::i18n::first_text(columns)
        }

        #[doc(hidden)]
        #[allow(unused_variables)]
        fn #read_with<#lang>(&self, #langs, accept: ::zeste::i18n::Accept) -> #read {
            #check
            let columns = langs.into().indexes().map(|at| match at {
                #(#arms)*
                _ => ::core::unreachable!("a language of the list"),
            }).collect();
            #q::i18n::first_text(columns)
        }
    }
}

/// One arm per language: its column, in a `CASE` on its status.
fn arms(
    model: &syn::Ident,
    field: &Translated,
    codes: &[String],
    status: bool,
) -> Vec<TokenStream> {
    let (name, key) = (&field.name, field.name.to_string());
    let q = quote!(::zeste::query);
    codes
        .iter()
        .enumerate()
        .map(|(i, code)| {
            let column = format_ident!("{name}_{code}");
            let statuses = format!("i18n_{code}");
            let text = quote!(#q::Operand::into_expr(#model::#column()));
            match (i, status) {
                (0, _) | (_, false) => quote!(#i => #text,),
                (_, true) => quote!(#i => ::zeste::i18n::accepted_text(
                    #text,
                    <#q::Path<()> as #q::Operand<()>>::into_expr(#q::Prefix::root::<#model>().col::<()>(#statuses)),
                    #key,
                    accept,
                ),),
            }
        })
        .collect()
}

fn doc(name: &syn::Ident, codes: &[String], status: bool) -> String {
    let columns: Vec<String> = codes.iter().rev().map(|c| format!("{name}_{c}")).collect();
    let rule = match status {
        true => ", each translation read when the application's rule accepts its status",
        false => "",
    };
    format!(
        "`{name}` in the first of `langs` whose column has a text, the master's last: \
         `COALESCE({})`{rule}.",
        columns.join(", ")
    )
}

/// A stored vector's search on `Model::i18n()`: `search(term)`, a condition
/// that holds when one language's vector matches the term, read as a search
/// box's in that language's configuration
/// (`search_fr @@ websearch_to_tsquery('french', $1) OR …`); every
/// language, whatever the request's.
pub fn search(
    model: &syn::Ident,
    field: &Translated,
    codes: &[String],
    configs: &[String],
) -> TokenStream {
    let name = &field.name;
    let in_one = format_ident!("{name}_in");
    let q = quote!(::zeste::query);
    let matches = codes.iter().zip(configs).map(|(code, config)| {
        let column = format_ident!("{name}_{code}");
        quote!(#model::#column().matches(#q::text_search::TsQuery::websearch(term).config(#config)))
    });
    let arms = codes.iter().zip(configs).enumerate().map(|(i, (code, config))| {
        let column = format_ident!("{name}_{code}");
        quote!(#i => #model::#column().matches(#q::text_search::TsQuery::websearch(term).config(#config)),)
    });
    let check = same_list(codes);
    let doc = format!(
        "`{name}` of any language matches `term`, read as a search box's in that language's \
         configuration ({}).",
        codes
            .iter()
            .zip(configs)
            .map(|(c, f)| format!("{c}: {f}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let one_doc = format!("`{name}` in `lang` alone matches `term`, in its configuration.");
    quote! {
        #[doc = #doc]
        pub fn #name(&self, term: &str) -> #q::Cond {
            #q::Cond::Or(::std::vec![#(#matches),*])
        }

        #[doc = #one_doc]
        pub fn #in_one<L: ::zeste::i18n::Language>(&self, lang: L, term: &str) -> #q::Cond {
            #check
            match lang.index() {
                #(#arms)*
                _ => ::core::unreachable!("a language of the list"),
            }
        }
    }
}
