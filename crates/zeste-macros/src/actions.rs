//! `#[actions]` on the `impl` block of a resource or a view: each
//! function marked `#[action(..)]` served as an action.
//!
//! [`expand`] reads and writes each marked function, in order (its
//! `#[action(..)]` read, then the function), refuses two actions of one
//! route, and writes `impl HasActions`; its children:
//!
//! - `args.rs`: `#[action(..)]`'s keys, and an action's path;
//! - `write.rs`: one action written from its function (also the views'
//!   `#[endpoint]`'s), with its parameters, its checks and its OpenAPI
//!   pieces in `write/`;
//! - `answer.rs`: the type an action answers, for the OpenAPI document;
//! - `answers.rs`: `answers(..)`, the refusals it says it may answer;
//! - `set.rs`: `#[actions(set = Name)]`, a named set of the host's
//!   actions; `sets.rs`: what a host that lists its sets writes.

mod answer;
pub(crate) mod answers;
mod args;
pub(crate) mod parts;
mod set;
pub(crate) mod sets;
mod write;

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{Error, ImplItem, ItemImpl, Result};

use args::parse_args;
pub use args::{
    ActionArgs, PartialArgs, PathPart, models, parse_key, path_parts, segments, touched,
};
pub use set::{SetName, parse_set};
pub use write::write;

/// A message for `assert!`, which reads it as a format string: its
/// braces (`{line}`) doubled.
pub fn literal(message: String) -> String {
    message.replace('{', "{{").replace('}', "}}")
}

/// What a block that has a mistake still gives its host: the names of
/// its actions, as far as they can be read, and no action. The mistake is
/// then the one error told.
pub fn placeholder(item: &ItemImpl, set: Option<&SetName>) -> TokenStream {
    let host = &item.self_ty;
    let names: Vec<String> = item
        .items
        .iter()
        .filter_map(|member| {
            let ImplItem::Fn(function) = member else {
                return None;
            };
            let attr = function
                .attrs
                .iter()
                .find(|a| a.path().is_ident("action"))?;
            Some(match parse_args(attr).ok().and_then(|args| args.name) {
                Some(name) => name.value(),
                None => function.sig.ident.unraw().to_string(),
            })
        })
        .collect();
    if let Some(set) = set {
        return set::placeholder(host, set, &names);
    }
    quote! {
        impl ::zeste::api::HasActions for #host {
            const NAMES: &'static [&'static str] = &[#(#names),*];

            fn actions() -> ::std::vec::Vec<::zeste::api::Action<Self>> {
                ::std::vec::Vec::new()
            }
        }
    }
}

/// One action, read from its function: what `#[actions]` and
/// `#[endpoint]` both write.
pub struct Written {
    /// The function that runs it from an `ActionInput`, and its entry
    /// in the list of actions.
    pub wrapper: TokenStream,
    pub entry: TokenStream,
    /// The checks that need the types: `const` assertions.
    pub checks: Vec<TokenStream>,
    /// Its name, its method (`GET`…), and whether it takes an object:
    /// with its path, its route, which two actions do not share.
    pub name: String,
    pub method: String,
    pub detail: bool,
    /// Its path, as written (its name when none is).
    pub path: String,
}

/// `#[actions]`: each marked function written, the routes checked, then
/// the block given back with `impl HasActions`, or, a named set
/// (`#[actions(set = Name)]`), with its type and `impl ActionSet`.
pub fn expand(mut item: ItemImpl, set: Option<SetName>) -> Result<TokenStream> {
    let host = item.self_ty.clone();
    let written = write_marked(&mut item, &host)?;
    one_name_each(&written)?;
    one_route_each(&written)?;
    Ok(match set {
        Some(set) => set::action_set(&item, &host, &set, &written),
        None => has_actions(&item, &host, &written),
    })
}

/// A path with each segment's name left out: `{line}` and `{code}` are
/// one place of the URL.
pub(crate) fn shape(path: &str) -> String {
    path.split('/')
        .map(|part| match part.starts_with('{') {
            true => "{}",
            false => part,
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// Each function marked `#[action(..)]`, in order: its attribute taken
/// off and read, then the function written; with where the attribute is.
fn write_marked(item: &mut ItemImpl, host: &syn::Type) -> Result<Vec<(Span, Written)>> {
    let mut written = Vec::new();
    for member in &mut item.items {
        let ImplItem::Fn(function) = member else {
            continue;
        };
        let Some(index) = function
            .attrs
            .iter()
            .position(|a| a.path().is_ident("action"))
        else {
            continue;
        };
        let attr = function.attrs.remove(index);
        let span = attr.span();
        let args = parse_args(&attr)?;
        written.push((span, write(function, args, host, span)?));
    }
    Ok(written)
}

/// Two actions of one name (on the list, or both on an object): a request
/// finds its action by name, and the name is also its rules', its
/// throttle's and its `operationId`'s. One URL with two methods is two
/// names at one `path`. Told at the second's attribute.
fn one_name_each(written: &[(Span, Written)]) -> Result<()> {
    for (i, (span, action)) in written.iter().enumerate() {
        let twin = written[..i]
            .iter()
            .find(|(_, other)| other.name == action.name && other.detail == action.detail);
        if let Some((_, other)) = twin {
            return Err(Error::new(
                *span,
                format!(
                    "two actions are named `{name}` ({first} and {second}): a request finds its \
                     action by name, and the name is its rules' and its operationId's. Name \
                     this one otherwise; both may answer at one path: \
                     `#[action({second}, path = \"{path}\")]` on a function of another name",
                    name = action.name,
                    first = other.method,
                    second = action.method,
                    path = action.path,
                ),
            ));
        }
    }
    Ok(())
}

/// Two actions of one method at one place of the URL: one would never be
/// reached. Told at the second's attribute.
fn one_route_each(written: &[(Span, Written)]) -> Result<()> {
    let shape = |w: &Written| shape(&w.path);
    for (i, (span, action)) in written.iter().enumerate() {
        if let Some((_, other)) = written[..i].iter().find(|(_, other)| {
            other.method == action.method
                && other.detail == action.detail
                && shape(other) == shape(action)
        }) {
            let place = match action.path.is_empty() {
                true => "the view's own path".to_owned(),
                false => format!("`{}`", action.path),
            };
            return Err(Error::new(
                *span,
                format!(
                    "the actions `{}` and `{}` both answer {} at {place}: give one another \
                     `path` or another method",
                    other.name, action.name, action.method
                ),
            ));
        }
    }
    Ok(())
}

/// The block, its marks taken off, the actions' checks, and `impl
/// HasActions`: their names (what the rules are checked against) and
/// their list, each with the function that runs it.
fn has_actions(item: &ItemImpl, host: &syn::Type, written: &[(Span, Written)]) -> TokenStream {
    let api = quote!(::zeste::api);
    let names = written.iter().map(|(_, w)| &w.name);
    let wrappers = written.iter().map(|(_, w)| &w.wrapper);
    let entries = written.iter().map(|(_, w)| &w.entry);
    let checks = written.iter().flat_map(|(_, w)| &w.checks);
    quote! {
        #item

        #(#checks)*

        impl #api::HasActions for #host {
            /// Their names: what the rules are checked against.
            const NAMES: &'static [&'static str] = &[#(#names),*];

            /// The actions declared with `#[action(..)]`.
            fn actions() -> ::std::vec::Vec<#api::Action<Self>> {
                #(#wrappers)*
                ::std::vec![#(#entries),*]
            }
        }
    }
}
