//! `#[endpoint]`: a view of one action, written as a function; its
//! attribute read with a view's keys and an action's, the function made
//! the action of a unit struct of its name.

use proc_macro2::TokenStream;
use quote::quote;
use syn::spanned::Spanned;
use syn::{Error, LitStr, Result};

use super::{Common, ViewDef};
use crate::actions;
use crate::resource::Rule;

/// `#[endpoint(METHOD, path = "…", rule(..), …)] async fn`: a view of one
/// action. The function becomes a unit struct of its name (what
/// `Api::endpoint` takes), and the function its associated function of
/// the same name, which the action runs.
pub fn endpoint(args: TokenStream, item: syn::ItemFn) -> Result<TokenStream> {
    let (common, action, rules) = parse_args(args.clone())?;
    let span = match args.is_empty() {
        true => item.sig.ident.span(),
        false => args.span(),
    };
    let mut args = action.finish(span)?;
    let name = item.sig.ident.clone();
    let path = common
        .path
        .clone()
        .ok_or_else(|| Error::new(span, "an endpoint says its URL: `path = \"…\"`"))?;
    // The action is at the view's own path, under the function's name.
    args.path = Some(LitStr::new("", path.span()));
    args.name = None;
    let vis = &item.vis;
    let attrs = &item.attrs;
    let description = crate::util::doc(&item.attrs);
    let host: syn::Type = syn::parse_quote!(#name);
    let mut function = syn::ImplItemFn {
        attrs: item.attrs.clone(),
        vis: syn::Visibility::Public(Default::default()),
        defaultness: None,
        sig: item.sig.clone(),
        block: (*item.block).clone(),
    };
    let written = actions::write(&mut function, args, &host, span)?;
    let implemented = ViewDef {
        name: name.clone(),
        common,
        path,
        rules,
        description,
        endpoint: true,
        sets: None,
    }
    .implement()?;
    let api = quote!(::zeste::api);
    let action_name = &written.name;
    let (wrapper, entry, checks) = (&written.wrapper, &written.entry, &written.checks);
    let shadow = shadow(&item.sig);
    let docs = attrs.iter().filter(|a| a.path().is_ident("doc"));
    Ok(quote! {
        #(#docs)*
        #[allow(non_camel_case_types)]
        #[derive(Debug, Clone, Copy)]
        #vis struct #name;

        const _: () = {
            #shadow

            #[allow(non_snake_case)]
            impl #name {
                #function
            }

            #(#checks)*

            impl #api::HasActions for #name {
                const NAMES: &'static [&'static str] = &[#action_name];

                fn actions() -> ::std::vec::Vec<#api::Action<Self>> {
                    #wrapper
                    ::std::vec![#entry]
                }
            }
        };

        #implemented
    })
}

/// For an argument named as the function (`async fn bill(#[path] bill:
/// InvoiceId)`): in a pattern, the name of a unit struct is that struct,
/// not a new variable. A function of that name hides it where the action is
/// written, and a variable may take a function's name.
fn shadow(sig: &syn::Signature) -> Option<TokenStream> {
    let name = &sig.ident;
    let same = |arg: &syn::FnArg| match arg {
        syn::FnArg::Typed(arg) => matches!(&*arg.pat, syn::Pat::Ident(p) if p.ident == *name),
        syn::FnArg::Receiver(_) => false,
    };
    sig.inputs.iter().any(same).then(|| {
        quote! {
            #[allow(dead_code, non_snake_case)]
            fn #name() {}
        }
    })
}

/// The endpoint's attribute: a view's keys, an action's, and its rules
/// (`rule(..)`, inside it).
fn parse_args(args: TokenStream) -> Result<(Common, actions::PartialArgs, Vec<Rule>)> {
    let mut common = Common::default();
    let mut action = actions::PartialArgs::default();
    let mut rules = Vec::new();
    let parser = syn::meta::parser(|meta| {
        if meta.path.is_ident("rule") {
            let mut rule = Rule::new(meta.path.span());
            meta.parse_nested_meta(|inner| rule.key(&inner))?;
            rules.push(rule.finish()?);
            return Ok(());
        }
        if meta.path.is_ident("path") {
            return common.key(&meta).map(|_| ());
        }
        if meta.path.is_ident("name") {
            return Err(meta
                .error("an endpoint's name is its function's: what its rules and its hooks see"));
        }
        if actions::parse_key(&meta, &mut action)? || common.key(&meta)? {
            return Ok(());
        }
        Err(meta.error(
            "unknown key: expected `GET`, `POST`, `PUT`, `PATCH`, `DELETE`, `path = \"…\"`, \
             `rule(..)`, `parameters(..)`, `options(..)`, `title = \"…\"`, `cached`, `touches(..)`, `status = …`, \
             `throttle(..)` or `answers(..)`",
        ))
    });
    syn::parse::Parser::parse2(parser, args)?;
    Ok((common, action, rules))
}
