//! `impl Resource` itself, what the routes, the rules and the documents
//! read of the resource: its types (model, output, filters, input, mode,
//! deletion's answer), its constants, its rules, and its functions,
//! written by the sibling files. And `impl Writes`, empty, unless `hooks`
//! says the application writes it.

use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::spanned::Spanned;

use super::{behaviours, describe, listing, nested, query};
use crate::resource::{Checked, ResourceDef, operations};

/// `impl Resource`.
pub(super) fn resource(def: &ResourceDef, checked: &Checked) -> TokenStream {
    let (api, name) = (quote!(::zeste::api), &def.name);
    let types = types(def);
    let constants = constants(def);
    let rules = rules(def);
    let query = query::functions(def);
    let listing = listing::functions(def, &checked.search);
    let actions = behaviours::actions(def);
    let exports = describe::exports(def);
    let options = describe::options(def);
    let behaved = behaviours::behaved(def);
    let parameters = describe::parameters(def);
    let nested = nested::in_resource(def, &checked.forms);
    quote! {
        impl #api::Resource for #name {
            #types
            #constants

            fn rules() -> ::std::vec::Vec<#api::Rule<Self::Mode>> {
                ::std::vec![#(#rules),*]
            }

            #query
            #listing
            #actions
            #exports
            #options
            #behaved
            #parameters
            #nested
        }
    }
}

/// Its types: the model, its output, filters and input (`NoInput` without
/// one), its mode (`()` without), what a deletion answers (`NoContent`
/// unless said).
fn types(def: &ResourceDef) -> TokenStream {
    let api = quote!(::zeste::api);
    let (model, out, filters) = (&def.model, &def.out, def.filters());
    let input = def
        .args
        .input
        .as_ref()
        .map_or_else(|| quote!(#api::NoInput<#model>), |i| quote!(#i));
    let mode = def
        .args
        .mode
        .as_ref()
        .map_or_else(|| quote!(()), |m| quote!(#m));
    let deletion = match &def.args.delete_answer {
        Some(answer) => quote_spanned!(answer.span()=> #answer),
        None => quote!(#api::NoContent),
    };
    quote! {
        type Model = #model;
        type Out = #out;
        type Filters = #filters;
        type In = #input;
        type Mode = #mode;
        type Deletion = #deletion;
    }
}

/// Its constants: its path, what the documents say of it, its page, how
/// it reads an unknown field, its throttle, its deletion, the operations
/// it takes away. Each but the path is there when said.
fn constants(def: &ResourceDef) -> TokenStream {
    let api = quote!(::zeste::api);
    let path = &def.path;
    let describe = describe::constants(def);
    let page = listing::page(def);
    let unknown = def
        .args
        .ignore_unknown_fields
        .then(|| quote!(const UNKNOWN_FIELDS: #api::UnknownFields = #api::UnknownFields::Ignore;));
    let throttle = def.args.throttle.as_ref().map(|throttle| {
        let declared = throttle.tokens();
        quote!(const THROTTLE: ::core::option::Option<#api::throttle::Declared> =
            ::core::option::Option::Some(#declared);)
    });
    let body_limit = def.args.body_limit.map(|bytes| {
        quote!(const BODY_LIMIT: ::core::option::Option<u64> = ::core::option::Option::Some(#bytes);)
    });
    let delete = def.args.delete.then(|| {
        quote!(
            const DELETE: bool = true;
        )
    });
    let without = operations::without(def);
    let lookup = lookup(def);
    quote! {
        const PATH: &'static str = #path;
        #lookup
        #describe
        #page
        #unknown
        #throttle
        #body_limit
        #delete
        #without
    }
}

/// `lookup = slug`: the field named, and the condition on it (the
/// model's path method: a field it does not have, or that is not a text,
/// does not compile).
fn lookup(def: &ResourceDef) -> Option<TokenStream> {
    let field = def.args.lookup.as_ref()?;
    let model = &def.model;
    let name = field.to_string();
    Some(quote_spanned! {field.span()=>
        const LOOKUP: ::core::option::Option<&'static str> = ::core::option::Option::Some(#name);
        fn lookup(value: &str) -> ::core::option::Option<::zeste::query::Cond> {
            ::core::option::Option::Some(
                ::zeste::api::lookup_text(<#model>::#field(), value),
            )
        }
    })
}

/// Each rule as a `Rule`: who, which actions (all unless said), in which
/// mode (`()` without modes; `check` makes sure each rule gives one when
/// there are).
fn rules(def: &ResourceDef) -> Vec<TokenStream> {
    let api = quote!(::zeste::api);
    def.rules
        .iter()
        .map(|rule| {
            let who = &rule.who;
            let actions = match &rule.actions {
                Some(names) => quote!(#api::Actions::Only(&[#(#names),*])),
                None => quote!(#api::Actions::All),
            };
            let mode = match &rule.mode {
                Some(mode) => quote!(#mode),
                None => quote!(()),
            };
            quote!(#api::Rule::new(#who, #actions, #mode))
        })
        .collect()
}

/// `impl Writes`, empty: the writes as they are. With `hooks`, the
/// application writes this implementation.
pub(super) fn writes(def: &ResourceDef) -> TokenStream {
    let name = &def.name;
    match def.args.hooks {
        true => TokenStream::new(),
        false => quote!(impl ::zeste::api::Writes for #name {}),
    }
}
