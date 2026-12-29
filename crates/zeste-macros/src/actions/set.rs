//! `#[actions(set = Name)]`: a named set of its host's actions, which
//! the host lists (`#[resource(.., actions(Name))]`). The block is
//! written as an anonymous one's, with, instead of `impl HasActions`, a
//! type `pub struct Name;` in the block's module and `impl
//! ActionSet<Host> for Name`: its name, its actions' names and routes
//! (what the host's checks across sets compare), its actions.

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::{Ident, ItemImpl, Result};

use super::{Written, shape};

/// The `Name` of `#[actions(set = Name)]`.
pub struct SetName(pub Ident);

/// `#[actions]`'s arguments: none (the anonymous block), or `set =
/// Name`.
pub fn parse_set(args: TokenStream) -> Result<Option<SetName>> {
    let mut set = None;
    let parser = syn::meta::parser(|meta| {
        if meta.path.is_ident("set") {
            set = Some(SetName(meta.value()?.parse()?));
            return Ok(());
        }
        Err(meta.error(
            "unknown key: expected `set = Name`: a named set of the host's actions, which it \
             lists (`#[resource(.., actions(Name))]`)",
        ))
    });
    syn::parse::Parser::parse2(parser, args)?;
    Ok(set)
}

/// The block, its marks taken off, its actions' checks, the set's type
/// and its `impl ActionSet`. The actions are listed by a function of the
/// host's (`Self` is the host there, as in the block), which the set
/// calls.
pub fn action_set(
    item: &ItemImpl,
    host: &syn::Type,
    set: &SetName,
    written: &[(Span, Written)],
) -> TokenStream {
    let api = quote!(::zeste::api);
    let lister = lister(set);
    let wrappers = written.iter().map(|(_, w)| &w.wrapper);
    let entries = written.iter().map(|(_, w)| &w.entry);
    let checks = written.iter().flat_map(|(_, w)| &w.checks);
    let names: Vec<String> = written.iter().map(|(_, w)| w.name.clone()).collect();
    let routes = written.iter().map(|(_, w)| declared(w));
    let set_type = set_type(host, set, &names, quote!(&[#(#routes),*]));
    quote! {
        #item

        #(#checks)*

        impl #host {
            #[doc(hidden)]
            #[allow(non_snake_case)]
            fn #lister() -> ::std::vec::Vec<#api::Action<Self>> {
                #(#wrappers)*
                ::std::vec![#(#entries),*]
            }
        }

        #set_type
    }
}

/// What a block that has a mistake still gives: the set's type, its
/// actions' names as far as they can be read, no route, no action. The
/// mistake is then the one error told.
pub fn placeholder(host: &syn::Type, set: &SetName, names: &[String]) -> TokenStream {
    let lister = lister(set);
    let api = quote!(::zeste::api);
    let set_type = set_type(host, set, names, quote!(&[]));
    quote! {
        impl #host {
            #[doc(hidden)]
            #[allow(non_snake_case)]
            fn #lister() -> ::std::vec::Vec<#api::Action<Self>> {
                ::std::vec::Vec::new()
            }
        }

        #set_type
    }
}

/// The host's function that lists the set's actions.
fn lister(set: &SetName) -> Ident {
    format_ident!("__zeste_action_set_{}", set.0)
}

/// `pub struct Name;` and its `impl ActionSet<Host>`.
fn set_type(host: &syn::Type, set: &SetName, names: &[String], routes: TokenStream) -> TokenStream {
    let (api, name) = (quote!(::zeste::api), &set.0);
    let (text, lister) = (name.to_string(), lister(set));
    let host_text = quote!(#host).to_string().replace(' ', "");
    let doc = format!(
        "The action set `{text}` of `{host_text}`: its actions written in an \
         `#[actions(set = {text})]` block, which `{host_text}` lists."
    );
    quote! {
        #[doc = #doc]
        #[derive(Debug, Clone, Copy)]
        pub struct #name;

        impl #api::ActionSet<#host> for #name {
            const NAME: &'static str = #text;
            const NAMES: &'static [&'static str] = &[#(#names),*];
            const ROUTES: &'static [#api::action_set::Declared] = #routes;

            fn actions() -> ::std::vec::Vec<#api::Action<#host>> {
                <#host>::#lister()
            }
        }
    }
}

/// An action's route, for the checks across sets.
fn declared(w: &Written) -> TokenStream {
    let (name, detail, method, path) = (&w.name, w.detail, &w.method, &w.path);
    let shape = shape(path);
    quote! {
        ::zeste::api::action_set::Declared {
            name: #name,
            detail: #detail,
            method: #method,
            path: #path,
            shape: #shape,
        }
    }
}
