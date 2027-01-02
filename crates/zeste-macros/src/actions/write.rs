//! One action written from its function (`write`, for `#[actions]` and
//! the views' `#[endpoint]`): the function that runs it from the request
//! (its handler: the segments, the query parameters, the body read, then
//! the function called), and its entry in the list of actions (its route
//! and what the OpenAPI document says of it).
//!
//! An [`Action`] holds what the pieces read of the function and its
//! attribute; [`Params`] what its parameters ask of the request, read in
//! `write/params.rs`. `write/checks.rs` writes the checks that need the
//! types, `write/openapi.rs` its answer's and body's schemas.

mod checks;
mod file;
mod openapi;
mod params;

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::ext::IdentExt;
use syn::{Error, Ident, LitStr, Result};

use super::{ActionArgs, PathPart, Written, path_parts, segments};

/// Reads the action `function` of `host`, marked with `args`. The
/// `#[query]`, `#[path]` and `#[body]` marks are taken off its arguments.
pub fn write(
    function: &mut syn::ImplItemFn,
    args: ActionArgs,
    host: &syn::Type,
    span: Span,
) -> Result<Written> {
    let action = Action::new(function, args, host, span)?;
    let params = Params::read(function)?;
    action.segments_read(&params)?;
    action.uploads_checked(&params)?;
    action.last_event_id_checked(&params)?;
    let checks = action.checks(&params);
    let answer = action.answer(&function.sig.output)?;
    let body = action.body(&params);
    let wrapper = action.wrapper(&params);
    let entry = action.entry(&params, answer, body);
    Ok(Written {
        wrapper,
        entry,
        checks,
        method: action.args.method.to_string(),
        name: action.name,
        detail: params.detail,
        path: action.path,
    })
}

/// An action being written: its function's name and doc, its attribute,
/// its name and path, its host.
struct Action<'a> {
    /// The function's name: the handler's too.
    ident: Ident,
    /// The function's doc comment: the operation's description.
    description: String,
    args: ActionArgs,
    host: &'a syn::Type,
    /// Where its attribute is.
    span: Span,
    /// `name = "…"`, or the function's.
    name: String,
    /// Its part of the URL: its name, or `path = "…"`, segments included;
    /// where it is written (the attribute when it is the name); its parts.
    path: String,
    path_span: Span,
    parts: Vec<PathPart>,
    /// The names of its own path's segments.
    own_segments: Vec<String>,
    /// It answers a file (`Result<Download, ApiError>`), and its function
    /// names `Download::stored`.
    file: bool,
    stored: bool,
}

/// What an action's parameters ask of the request: what reads them, and
/// what the function is called with.
///
/// A parameter marked `#[query]`, `#[path]` or `#[body]` is read from the
/// request as its type. Each other one is recognized by its name; the one
/// that is none of the known names is the object of a detail action.
#[derive(Default)]
struct Params {
    /// The function's arguments, in order.
    call: Vec<TokenStream>,
    /// It takes an object: a detail action.
    detail: bool,
    /// The `#[query]` and `#[body]` reads, by the parser.
    reads: Vec<TokenStream>,
    /// The `#[path]` reads: a segment that does not parse is a 404.
    segment_reads: Vec<TokenStream>,
    /// After the parser is done: a required or defaulted parameter's
    /// value, the object.
    takes: Vec<TokenStream>,
    /// The OpenAPI document's query parameters and path parameters.
    described: Vec<TokenStream>,
    /// The typed parameters' (`#[parameters]`): a list each.
    described_many: Vec<TokenStream>,
    path_described: Vec<TokenStream>,
    query_names: Vec<String>,
    /// The `#[path]` arguments, and where each is written.
    path_names: Vec<(String, Span)>,
    /// The type of its `#[body]`.
    body: Option<syn::Type>,
    /// Where its `Uploads` argument is, when it has one.
    uploads: Option<Span>,
    /// Where its `LastEventId` argument is, when it has one.
    last_event_id: Option<Span>,
}

impl<'a> Action<'a> {
    /// The action's name and path: an `async fn` only, a path that is
    /// one.
    fn new(
        function: &syn::ImplItemFn,
        args: ActionArgs,
        host: &'a syn::Type,
        span: Span,
    ) -> Result<Action<'a>> {
        let ident = function.sig.ident.clone();
        let description = crate::util::doc(&function.attrs).unwrap_or_default();
        if function.sig.asyncness.is_none() {
            return Err(Error::new(ident.span(), "an action is an `async fn`"));
        }
        let name = args
            .name
            .as_ref()
            .map_or_else(|| ident.unraw().to_string(), LitStr::value);
        let (path, path_span, parts) = match &args.path {
            Some(lit) => (lit.value(), lit.span(), path_parts(lit)?),
            None => (name.clone(), span, vec![PathPart::Text(name.clone())]),
        };
        let own_segments = segments(&parts);
        let answer = super::answer::answer_type(&function.sig.output, host).ok();
        let file = file::answers_a_file(answer.as_ref());
        file::checked(&args, file, &name, span)?;
        crate::actions::answers::checked(&args, file, &name)?;
        Ok(Action {
            ident,
            description,
            args,
            host,
            span,
            name,
            path,
            path_span,
            parts,
            own_segments,
            file,
            stored: file && file::names_stored(&function.block),
        })
    }

    /// The handler: the function the list of actions runs, from the
    /// request's `ActionInput`, that reads the parameters, calls the
    /// action, and answers its value (its files told, as a list's are).
    fn wrapper(&self, params: &Params) -> TokenStream {
        let (api, private) = (quote!(::zeste::api), quote!(::zeste::__private));
        let (ident, host) = (&self.ident, self.host);
        let (segment_reads, reads) = (&params.segment_reads, &params.reads);
        let (takes, call) = (&params.takes, &params.call);
        let declared = match &self.args.file {
            Some(lit) => quote!(::core::option::Option::Some(#lit)),
            None => quote!(::core::option::Option::None),
        };
        let answered = match (self.args.sse, self.file) {
            // Its stream kept in the context: the pipeline answers it.
            (true, _) => quote!(#api::sse::answered(ctx, out)),
            // Its file kept in the context: the pipeline, which has the
            // request, answers it.
            (_, true) => quote!(#api::download::answered(ctx, out, #declared)),
            // Its files told, as a list's are.
            _ => quote!(#api::files::to_value(ctx, out).await),
        };
        quote! {
            #[allow(unused_variables)]
            fn #ident<'a>(
                ctx: &'a #api::Ctx,
                input: #api::ActionInput<#host>,
            ) -> #api::BoxFuture<'a, ::core::result::Result<#private::serde_json::Value, #api::ApiError>> {
                ::std::boxed::Box::pin(async move {
                    let #api::ActionInput { mode, object, params, body, segments, .. } = input;
                    // A segment that does not parse names nothing: a 404.
                    #(#segment_reads)*
                    // Every wrong parameter is answered at once.
                    let mut parser = #private::raw_parser(&params);
                    #(#reads)*
                    parser.finish()?;
                    #(#takes)*
                    let out = <#host>::#ident(#(#call),*).await?;
                    #answered
                })
            }
        }
    }

    /// Its entry in the list of actions: its route (method, path, detail),
    /// its handler, what the document says of it, its cache and throttle.
    fn entry(&self, params: &Params, answer: TokenStream, body: TokenStream) -> TokenStream {
        let api = quote!(::zeste::api);
        let (name, path, ident) = (&self.name, &self.path, &self.ident);
        let (detail, description) = (params.detail, &self.description);
        let (described, path_described) = (&params.described, &params.path_described);
        let many = &params.described_many;
        let segment_reads = &params.segment_reads;
        let method = match self.args.method.to_string().as_str() {
            "GET" => quote!(#api::Method::Get),
            "PUT" => quote!(#api::Method::Put),
            "PATCH" => quote!(#api::Method::Patch),
            "DELETE" => quote!(#api::Method::Delete),
            _ => quote!(#api::Method::Post),
        };
        let models = &self.args.reads;
        let reads_tables = quote! {{
            const READS: &[&str] = &[#(<#models as ::zeste::query::Model>::TABLE),*];
            READS
        }};
        let (cached, status) = (self.args.cached, self.args.status);
        let throttle = crate::throttle::option(&self.args.throttle);
        let touches = super::touched(self.args.touches.as_deref());
        let transfer = self.transfer();
        let answers = {
            use crate::actions::answers::{Of, tokens};
            tokens(&self.args.answers, Of::Action, &self.name)
        };
        quote! {
            #api::Action {
                name: #name,
                detail: #detail,
                method: #method,
                path: #path,
                run: #ident,
                parameters: || {
                    #[allow(unused_mut)]
                    let mut described = ::std::vec![#(#described),*];
                    #(described.extend(#many);)*
                    described
                },
                segments: {
                    #[allow(unused_variables)]
                    fn segments(
                        segments: &#api::view::Segments,
                    ) -> ::core::result::Result<(), #api::ApiError> {
                        #(#segment_reads)*
                        ::core::result::Result::Ok(())
                    }
                    segments
                },
                path_parameters: || ::std::vec![#(#path_described),*],
                body: #body,
                description: #description,
                cached: #cached,
                reads: #reads_tables,
                status: #status,
                throttle: #throttle,
                touches: #touches,
                answer: #answer,
                transfer: #transfer,
                answers: #answers,
            }
        }
    }
}
