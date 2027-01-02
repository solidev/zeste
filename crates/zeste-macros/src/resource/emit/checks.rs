//! The checks a resource's derive cannot make itself, written as `const`
//! assertions the compiler evaluates once the types are known: the query
//! parameters it reads have distinct names, and each action a rule names
//! is one the resource answers.

use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};

use crate::resource::ResourceDef;

/// The query parameters' names, distinct: its filters', its
/// `parameters(..)`, its behaviours', and those zeste reads itself.
pub(super) fn names(def: &ResourceDef) -> TokenStream {
    let api = quote!(::zeste::api);
    let (name, model, filters) = (&def.name, &def.model, def.filters());
    let (listed, behaviours) = (&def.args.parameters, &def.args.behaviours);
    let before = format!("`{name}` reads two query parameters named `");
    let after = "`: among its filters, its \
         `parameters(..)`, its behaviours' and zeste's own (page, page_size, limit, offset, cursor, ordering, search, \
         fields, omit, include, format, export, no_cache, nocache, and lang with the feature `i18n`)";
    quote! {
        const _: () = #api::parameters::refuse_repeated(
            &[
                <#filters as #api::FilterSet<#model>>::NAMES,
                #(<#listed as #api::Parameters>::NAMES,)*
                #(<<#behaviours as #api::Behaviour<#name>>::Parameters as #api::Parameters>::NAMES,)*
                #api::parameters::RESERVED,
            ],
            #before,
            #after
        );
    }
}

/// Every action a rule names is one the resource answers: a list, a
/// retrieve…, one of its `#[actions]`, one of its behaviours'. Told where
/// the rule names it.
pub(super) fn rules(def: &ResourceDef) -> TokenStream {
    let (api, name) = (quote!(::zeste::api), &def.name);
    let checks = def.rules.iter().flat_map(|rule| {
        let names = rule.actions.iter().flatten();
        names.zip(rule.spans.iter().copied()).map(|(action, span)| {
            let message = format!(
                "a rule of `{name}` names `{action}`: the resource has no such action \
                 (its operations, its `#[actions]`, its behaviours' actions)"
            );
            quote_spanned! {span=>
                const _: () = ::core::assert!(
                    #api::parameters::one_of(#name::__ZESTE_ACTIONS, #action),
                    #message
                );
            }
        })
    });
    quote!(#(#checks)*)
}
