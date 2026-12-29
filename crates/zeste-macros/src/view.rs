//! `#[derive(View)]` and `#[endpoint]`: an API's page that is no
//! resource, its actions written in an `#[actions]` block (a view) or as
//! one function (an endpoint).
//!
//! - `view.rs`: the attribute keys both share ([`Common`]), the view as
//!   read ([`ViewDef`]), the derive;
//! - `check.rs`: its path and its rules checked;
//! - `emit.rs`: what a view writes, for both;
//! - `endpoint.rs`: `#[endpoint]`.

mod check;
mod emit;
mod endpoint;

pub use endpoint::endpoint;

use proc_macro2::TokenStream;
use quote::quote;
use syn::ext::IdentExt;
use syn::parse::Parse;
use syn::{DeriveInput, Error, LitStr, Result, Token};

use crate::resource::{Rule, parse_rule};

/// What a view's `#[view(..)]` and an endpoint's attribute share: its
/// path, its typed parameters, its options.
#[derive(Default)]
struct Common {
    path: Option<LitStr>,
    parameters: Vec<syn::Type>,
    /// `options(name = value, flag)`: kept for the plugins.
    options: Vec<(String, TokenStream)>,
    /// `title = "…"`: its name for readers.
    title: Option<LitStr>,
    /// `throttle(..)`: its actions' budget.
    throttle: Option<crate::throttle::Throttle>,
}

/// A `title = "…"` (or `one = "…"`): a string that says something.
pub(crate) fn title(meta: &syn::meta::ParseNestedMeta) -> Result<LitStr> {
    let title: LitStr = meta.value()?.parse()?;
    if title.value().trim().is_empty() {
        return Err(Error::new(
            title.span(),
            "an empty title: leave it out, and zeste makes one from the path",
        ));
    }
    Ok(title)
}

impl Common {
    /// One key of them; `false` when it is none of theirs.
    fn key(&mut self, meta: &syn::meta::ParseNestedMeta) -> Result<bool> {
        if meta.path.is_ident("path") {
            self.path = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("title") {
            self.title = Some(title(meta)?);
        } else if meta.path.is_ident("throttle") {
            self.throttle = Some(crate::throttle::parse(meta)?);
        } else if meta.path.is_ident("parameters") {
            let content;
            syn::parenthesized!(content in meta.input);
            let types = content.parse_terminated(syn::Type::parse, Token![,])?;
            self.parameters.extend(types);
        } else if meta.path.is_ident("options") {
            meta.parse_nested_meta(|option| {
                let name = option
                    .path
                    .get_ident()
                    .ok_or_else(|| option.error("expected a name"))?
                    .unraw()
                    .to_string();
                let value = if option.input.peek(Token![=]) {
                    match option.value()?.parse::<syn::Lit>()? {
                        syn::Lit::Int(i) => quote!(Int(#i)),
                        syn::Lit::Str(s) => quote!(Str(#s)),
                        syn::Lit::Bool(b) => quote!(Bool(#b)),
                        other => {
                            return Err(Error::new(
                                other.span(),
                                "an option is an integer, a string or a boolean",
                            ));
                        }
                    }
                } else {
                    quote!(Bool(true))
                };
                self.options.push((name, value));
                Ok(())
            })?;
        } else {
            return Ok(false);
        }
        Ok(true)
    }
}

/// A view, as its derive (or `#[endpoint]`) reads it: what [`ViewDef::implement`]
/// writes from.
struct ViewDef {
    /// The struct's name, or the endpoint's function's.
    name: syn::Ident,
    common: Common,
    /// `common`'s path, which a view must have.
    path: LitStr,
    /// Who may run which action.
    rules: Vec<Rule>,
    /// The doc comment, its description in the OpenAPI document.
    description: Option<String>,
    /// Written by `#[endpoint]`: one action, a title from its name.
    endpoint: bool,
    /// `#[view(.., actions(Live, Totals))]`: its action sets; none, its
    /// anonymous `#[actions]` block.
    sets: Option<crate::actions::sets::Sets>,
}

impl ViewDef {
    /// The view checked, then its items written.
    fn implement(&self) -> Result<TokenStream> {
        let segments = self.check()?;
        Ok(self.emit(&segments))
    }
}

/// `#[derive(View)]`.
pub fn expand(input: DeriveInput) -> Result<TokenStream> {
    let name = &input.ident;
    if !input.generics.params.is_empty() {
        return Err(Error::new_spanned(
            &input.generics,
            "a view is not generic: its path and its actions are its own",
        ));
    }
    let mut common = Common::default();
    let mut rules = Vec::new();
    let mut sets = None;
    let mut mistake: Option<Error> = None;
    for attr in &input.attrs {
        if attr.path().is_ident("view") {
            attr.parse_nested_meta(|meta| {
                if common.key(&meta)? {
                    return Ok(());
                }
                if meta.path.is_ident("actions") {
                    // Told beside the view, written without sets: one error.
                    match view_sets(&meta, sets.is_some()) {
                        Ok(listed) => sets = Some(listed),
                        Err(error) => mistake = Some(error),
                    }
                    return Ok(());
                }
                Err(meta.error(
                    "unknown key: expected `path = \"…\"`, `title = \"…\"`, `parameters(..)`, \
                     `options(..)`, `throttle(..)` or `actions(..)`",
                ))
            })?;
        } else if attr.path().is_ident("rule") {
            rules.push(parse_rule(attr)?);
        }
    }
    let path = common
        .path
        .clone()
        .ok_or_else(|| Error::new(name.span(), "missing #[view(path = \"…\")]: the view's URL"))?;
    ViewDef {
        name: name.clone(),
        common,
        path,
        rules,
        description: crate::util::doc(&input.attrs),
        endpoint: false,
        sets,
    }
    .implement()
    .map(|view| {
        let mistake = mistake.map(|error| error.into_compile_error());
        quote!(#view #mistake)
    })
}

/// A view's `actions(Live, Totals)`: its sets, given once; without them
/// its actions are its `#[actions]` block's, so `actions` alone is not a
/// key of a view's.
fn view_sets(meta: &syn::meta::ParseNestedMeta, again: bool) -> Result<crate::actions::sets::Sets> {
    if !meta.input.peek(syn::token::Paren) {
        return Err(meta.error(
            "a view's actions are its `#[actions]` block's without a key: `actions(..)` \
             lists its action sets (`actions(Live, Totals)`)",
        ));
    }
    let sets = crate::actions::sets::parse(meta)?;
    match again {
        true => Err(meta.error("`actions(..)` is given twice: list every set in one")),
        false => Ok(sets),
    }
}
