//! An action's parameters read into [`Params`], one by one, in order: a
//! `#[body]` (deserialized from the request's JSON), a `#[path]` (a
//! segment of the URL, by its name), a `#[query]` (a query parameter,
//! optional, defaulted or required), or one zeste gives by its name
//! (`ctx`, `mode`, `params`), or the object of a detail action. The marks
//! are taken off the function, which is given back as written otherwise.

use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{Error, FnArg, Ident, LitStr, Pat, PatType, Result};

use super::Params;

impl Params {
    /// The function's parameters, read; the first mistake told at it.
    pub(super) fn read(function: &mut syn::ImplItemFn) -> Result<Params> {
        let mut params = Params::default();
        for input in &mut function.sig.inputs {
            let span = input.span();
            let FnArg::Typed(typed) = input else {
                return Err(Error::new(span, "an action has no `self`"));
            };
            let Pat::Ident(pattern) = &*typed.pat else {
                return Err(Error::new(typed.pat.span(), "expected a parameter name"));
            };
            let ident = pattern.ident.clone();
            let marked = |name: &str| typed.attrs.iter().position(|a| a.path().is_ident(name));
            if let Some(at) = marked("body") {
                params.body(typed, at, &ident, span)?;
            } else if let Some(at) = marked("path") {
                params.path(typed, at, &ident)?;
            } else if let Some(at) = marked("query") {
                params.query(typed, at, &ident)?;
            } else if let Some(at) = marked("parameters") {
                params.parameters(typed, at, &ident)?;
            } else if is_uploads(&typed.ty) {
                params.uploads(&ident, span)?;
            } else if is_named(&typed.ty, "LastEventId") {
                params.last_event_id(&ident, span);
            } else {
                let given = params.given(&ident, &typed.ty)?;
                params.call.push(given);
            }
        }
        Ok(params)
    }

    /// `uploads: Uploads`: the body as it comes, read by the action once
    /// its rules and its object are checked. One, never with `#[body]`.
    fn uploads(&mut self, ident: &Ident, span: Span) -> Result<()> {
        let api = quote!(::zeste::api);
        if self.body.is_some() || self.uploads.is_some() {
            return Err(Error::new(span, ONE_BODY));
        }
        self.takes.push(quote! {
            let #ident = #api::Uploads::of(ctx)?;
        });
        self.call.push(quote!(#ident));
        self.uploads = Some(span);
        Ok(())
    }

    /// `last: LastEventId`: the `Last-Event-ID` the browser sent, for an
    /// `sse` action (checked in `write.rs`).
    fn last_event_id(&mut self, ident: &Ident, span: Span) {
        let api = quote!(::zeste::api);
        self.takes.push(quote! {
            let #ident = #api::LastEventId::of(ctx);
        });
        self.call.push(quote!(#ident));
        self.last_event_id = Some(span);
    }

    /// `#[body] body: T`: the request's JSON as a `T`, one per action.
    fn body(&mut self, typed: &mut PatType, at: usize, ident: &Ident, span: Span) -> Result<()> {
        let api = quote!(::zeste::api);
        if self.uploads.is_some() {
            return Err(Error::new(span, ONE_BODY));
        }
        if self.body.is_some() {
            return Err(Error::new(span, "an action reads one body: one `#[body]`"));
        }
        typed.attrs.remove(at);
        let ty = &typed.ty;
        self.reads.push(quote! {
            let #ident: #ty = #api::input::body_as(&body)?;
        });
        self.call.push(quote!(#ident));
        self.body = Some((**ty).clone());
        Ok(())
    }

    /// `#[path] line: LineId`: the segment `{line}`, read once, never an
    /// `Option`.
    fn path(&mut self, typed: &mut PatType, at: usize, ident: &Ident) -> Result<()> {
        let api = quote!(::zeste::api);
        let attr = typed.attrs.remove(at);
        if !matches!(attr.meta, syn::Meta::Path(_)) {
            return Err(Error::new(
                attr.span(),
                "`#[path]` takes nothing: the argument's name is the segment's \
                 (`#[path] line: LineId` reads `{line}`)",
            ));
        }
        let segment = ident.to_string().trim_start_matches('_').to_owned();
        if self.path_names.iter().any(|(n, _)| *n == segment) {
            return Err(Error::new(
                ident.span(),
                format!("the segment `{{{segment}}}` is read twice"),
            ));
        }
        let ty = &typed.ty;
        if crate::util::inner(ty, "Option").is_some() {
            return Err(Error::new(
                ty.span(),
                "a segment of the path is always there: `#[path]` is not an `Option`",
            ));
        }
        let schema = crate::util::text_schema(ty);
        self.path_described
            .push(quote!(#api::openapi::Parameter::path(#segment, #schema)));
        self.segment_reads.push(quote_spanned! {ty.span()=>
            let #ident: #ty = segments.read::<#ty>(#segment)?;
        });
        self.call.push(quote!(#ident));
        self.path_names.push((segment, ident.span()));
        Ok(())
    }

    /// `#[parameters] period: Period`: a struct of typed parameters
    /// (`#[derive(Parameters)]`), read by the action's parser (its
    /// errors are the request's 400 with the others), described with
    /// the action's.
    fn parameters(&mut self, typed: &mut PatType, at: usize, ident: &Ident) -> Result<()> {
        let api = quote!(::zeste::api);
        let attr = typed.attrs.remove(at);
        if !matches!(attr.meta, syn::Meta::Path(_)) {
            return Err(Error::new(
                attr.span(),
                "`#[parameters]` takes nothing: the argument's type says them",
            ));
        }
        let ty = &typed.ty;
        self.reads.push(quote_spanned! {ty.span()=>
            let #ident: #ty = <#ty as #api::Parameters>::read(&mut parser);
        });
        self.described_many
            .push(quote!(<#ty as #api::Parameters>::describe()));
        self.call.push(quote!(#ident));
        Ok(())
    }

    /// `#[query] since: Option<Date>`, `#[query(name = "…", default = …)]`:
    /// absent is `None` for an `Option`, the default for a defaulted one,
    /// and an error of the request for the others.
    fn query(&mut self, typed: &mut PatType, at: usize, ident: &Ident) -> Result<()> {
        let api = quote!(::zeste::api);
        let attr = typed.attrs.remove(at);
        let (query, default) = query_attr(&attr, ident)?;
        self.query_names.push(query.clone());
        let ty = &typed.ty;
        crate::dates::chrono_type(ty)?;
        let sent = crate::util::inner(ty, "Option");
        let schema = crate::util::text_schema(sent.unwrap_or(ty));
        let required = sent.is_none() && default.is_none();
        self.described.push(quote! {
            #api::openapi::Parameter::new(#query, #schema).required(#required)
        });
        // What a value that does not parse is told: its type's
        // message, as a filter's.
        let message = crate::util::text_messages(sent.unwrap_or(ty)).0;
        match (crate::util::inner(ty, "Option"), default) {
            (Some(_), Some(default)) => {
                return Err(Error::new(
                    default.span(),
                    "a parameter with a default is not an Option: it always has a value",
                ));
            }
            // Optional: absent is `None`.
            (Some(sent), None) => {
                self.reads
                    .push(quote!(let #ident: #ty = parser.read_as::<#sent>(#query, #message);));
            }
            (None, Some(default)) => {
                self.reads.push(quote! {
                    let #ident: ::core::option::Option<#ty> = parser.read_as::<#ty>(#query, #message);
                });
                self.takes.push(quote! {
                    let #ident: #ty = #ident.unwrap_or_else(|| ::core::convert::Into::into(#default));
                });
            }
            // Required: its absence is an error of the request.
            (None, None) => {
                self.reads.push(quote! {
                    let #ident: ::core::option::Option<#ty> = parser.required_as::<#ty>(#query, #message);
                });
                self.takes.push(quote! {
                    let #ident: #ty = #ident.expect("the parser refused its absence");
                });
            }
        }
        self.call.push(quote!(#ident));
        Ok(())
    }

    /// A parameter zeste gives by its name (`ctx`, `mode`, `params`; `_ctx`
    /// is `ctx`: an unused parameter keeps its meaning), or the object of
    /// a detail action, at most one.
    fn given(&mut self, ident: &Ident, ty: &syn::Type) -> Result<TokenStream> {
        Ok(match ident.to_string().trim_start_matches('_') {
            "ctx" => quote!(ctx),
            "mode" => quote!(mode),
            "params" => quote!(&params),
            "body" => {
                return Err(Error::new(
                    ident.span(),
                    "an action reads its body as a type: `#[body] body: MyBody` (a struct \
                     that derives `Deserialize` and `zeste::JsonSchema`), or \
                     `#[body] body: zeste::api::AnyJson` for any JSON",
                ));
            }
            _ if self.detail => {
                return Err(Error::new(
                    ident.span(),
                    "an action takes `ctx`, `mode`, `params`, `body`, parameters marked \
                     `#[query]`, `#[path]`, `#[parameters]` or `#[body]`, and at most one other parameter, its \
                     object",
                ));
            }
            // The others are known by their name: one of their types
            // under another name is a misspelt name, not the object.
            _ if misnamed(ty).is_some() => {
                let (what, name) = misnamed(ty).expect("checked");
                return Err(Error::new(
                    ident.span(),
                    format!("{what} is the parameter named `{name}`: name it so (or `_{name}`)"),
                ));
            }
            _ => {
                let api = quote!(::zeste::api);
                self.detail = true;
                // Taken as the type written, so that a misspelt `mode`
                // (`mod: ReservationMode`), or an object on a view, is
                // refused on it.
                self.takes.push(quote_spanned! {ty.span()=>
                    let #ident: #ty = #api::view::object::<#ty, _>(object)?;
                });
                quote!(#ident)
            }
        })
    }
}

/// An action reads its body once.
const ONE_BODY: &str = "an action reads its body once: `Uploads` reads it as it comes, \
                        `#[body]` reads it whole; keep one";

/// Is `ty` zeste's `Uploads` (by any path to it)?
fn is_uploads(ty: &syn::Type) -> bool {
    is_named(ty, "Uploads")
}

/// Is `ty` the type `name` of zeste, by any path to it (`Uploads`,
/// `zeste::api::LastEventId`)?
fn is_named(ty: &syn::Type, name: &str) -> bool {
    let syn::Type::Path(path) = ty else {
        return false;
    };
    path.path
        .segments
        .last()
        .is_some_and(|last| last.ident == name && last.arguments.is_none())
}

/// `#[query]`'s name (the argument's, without a leading `_`, unless
/// `name = "…"`) and `default = …`.
fn query_attr(attr: &syn::Attribute, ident: &Ident) -> Result<(String, Option<syn::Expr>)> {
    let mut query = ident.unraw().to_string().trim_start_matches('_').to_owned();
    let mut default: Option<syn::Expr> = None;
    if !matches!(attr.meta, syn::Meta::Path(_)) {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("name") {
                query = meta.value()?.parse::<LitStr>()?.value();
            } else if meta.path.is_ident("default") {
                default = Some(meta.value()?.parse()?);
            } else {
                return Err(meta.error("expected `name = \"…\"` or `default = …`"));
            }
            Ok(())
        })?;
    }
    Ok((query, default))
}

/// A parameter zeste gives by its name, given another, told by its type:
/// `&Ctx` is `ctx`, `&QueryParams` `params`. What it is and its name.
fn misnamed(ty: &syn::Type) -> Option<(&'static str, &'static str)> {
    let ty = match ty {
        syn::Type::Reference(r) => &*r.elem,
        ty => ty,
    };
    let syn::Type::Path(path) = ty else {
        return None;
    };
    match path.path.segments.last()?.ident.to_string().as_str() {
        "Ctx" => Some(("the request's context", "ctx")),
        "QueryParams" => Some(("the query string", "params")),
        _ => None,
    }
}
