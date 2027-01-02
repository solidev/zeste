//! What an action's derive checks of its path and parameters: a segment
//! of its own path no argument reads is refused at once; what needs the
//! host's type (its view's segments, whether it is a view) is written as
//! `const` assertions the compiler evaluates, each told where it is
//! written.

use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::{Error, Result};

use super::{Action, Params};
use crate::actions::{PathPart, literal};

impl Action<'_> {
    /// Each segment of its path is read by a `#[path]` argument of its
    /// name; a `#[path]` argument that names none of them is one of its
    /// view's (checked in `checks`, with the types).
    pub(super) fn segments_read(&self, params: &Params) -> Result<()> {
        let name = &self.name;
        for segment in &self.own_segments {
            if !params.path_names.iter().any(|(n, _)| n == segment) {
                return Err(Error::new(
                    self.path_span,
                    format!(
                        "the segment `{{{segment}}}` of the action `{name}`'s path is read by no \
                         argument: add `#[path] {segment}: …`"
                    ),
                ));
            }
        }
        Ok(())
    }

    /// The checks, in order: each `#[path]` not of its own path is one of
    /// its view's, and every segment of its view's path is read; on a
    /// resource, a path of its own; a view's `cached` action names its
    /// models; its `#[query]` names are distinct, none of zeste's.
    pub(super) fn checks(&self, params: &Params) -> Vec<TokenStream> {
        let mut checks = self.view_segments(params);
        checks.extend(self.on_resource(params.detail));
        checks.extend(self.cached_models());
        checks.push(self.query_names(params));
        checks
    }

    /// A `#[path]` argument not of its own path names a segment of its
    /// view's; every segment of the view's path is read.
    fn view_segments(&self, params: &Params) -> Vec<TokenStream> {
        let (api, host, name) = (quote!(::zeste::api), self.host, &self.name);
        let mut checks = Vec::new();
        let host_name = quote!(#host).to_string().replace(' ', "");
        for (segment, span) in &params.path_names {
            if self.own_segments.contains(segment) {
                continue;
            }
            let message = literal(format!(
                "`#[path] {segment}`: the action `{name}` has no segment `{{{segment}}}`, in its \
                 path nor in its view's"
            ));
            checks.push(quote_spanned! {*span=>
                const _: () = ::core::assert!(
                    #api::parameters::one_of(&[<#host as #api::Host>::SEGMENTS], #segment),
                    #message
                );
            });
        }
        let read_names: Vec<&String> = params.path_names.iter().map(|(n, _)| n).collect();
        let message = literal(format!(
            "the action `{name}` does not read every segment of `{host_name}`'s path: each \
             `{{name}}` of `#[view(path = …)]` is an argument `#[path] name: …` of each action"
        ));
        let span = self.span;
        checks.push(quote_spanned! {span=>
            const _: () = ::core::assert!(
                #api::view::contains_all(&[#(#read_names),*], <#host as #api::Host>::SEGMENTS),
                #message
            );
        });
        checks
    }

    /// On a resource, a path of its own: not empty, not starting with a
    /// segment where `{id}` is, no segment named `id` beside it.
    fn on_resource(&self, detail: bool) -> Option<TokenStream> {
        let (api, host, name) = (quote!(::zeste::api), self.host, &self.name);
        let starts_with_segment = matches!(self.parts.first(), Some(PathPart::Segment(_)));
        let resource_refuses = if self.parts.is_empty() {
            Some(format!(
                "the action `{name}` has an empty path, which on a resource is its list's or its \
                 object's: `path = \"\"` is for a view's action"
            ))
        } else if starts_with_segment && !detail {
            Some(format!(
                "the action `{name}`'s path starts with a segment, which on a resource is where an \
                 object's `{{id}}` is: start it with a text (`path = \"by_code/{{code}}\"`)"
            ))
        } else if detail && self.own_segments.iter().any(|s| s == "id") {
            Some(format!(
                "the action `{name}` names a segment `{{id}}`, which a resource's object already \
                 has in its path: name it otherwise"
            ))
        } else {
            None
        };
        let path_span = self.path_span;
        resource_refuses.map(literal).map(|message| {
            quote_spanned! {path_span=>
                const _: () = ::core::assert!(<#host as #api::Host>::VIEW, #message);
            }
        })
    }

    /// A view's `cached` action names the tables it reads: it has none of
    /// its own for a write to make it stale.
    fn cached_models(&self) -> Option<TokenStream> {
        if !self.args.cached || !self.args.reads.is_empty() {
            return None;
        }
        let (api, host, name) = (quote!(::zeste::api), self.host, &self.name);
        let message = format!(
            "the action `{name}` of a view is `cached` without its models: say the models \
             whose tables its answer reads, `cached(Line, Station)`, so that a write to one \
             makes it stale"
        );
        let span = self.span;
        Some(quote_spanned! {span=>
            const _: () = ::core::assert!(!<#host as #api::Host>::VIEW, #message);
        })
    }

    /// Its `#[query]` names: not one zeste reads itself, not twice. On a
    /// view zeste reads fewer, and the sentence says which.
    fn query_names(&self, params: &Params) -> TokenStream {
        let (api, name, query_names) = (quote!(::zeste::api), &self.name, &params.query_names);
        let host = self.host;
        let before = format!("the action `{name}` reads the `#[query]` parameter `");
        let after = |names: &str| {
            format!(
                "` twice, or under a name zeste reads itself ({names}no_cache, nocache, and lang \
                 with the feature `i18n`): give it another with `#[query(name = \"…\")]`"
            )
        };
        let on_view = after("on a view: ");
        let on_resource = after(
            "page, page_size, limit, offset, cursor, ordering, search, fields, omit, include, \
             format, export, ",
        );
        quote! {
            const _: () = #api::parameters::refuse_repeated(
                &[
                    &[#(#query_names),*],
                    #api::parameters::reserved(<#host as #api::Host>::VIEW),
                ],
                #before,
                if <#host as #api::Host>::VIEW { #on_view } else { #on_resource },
            );
        }
    }
}
