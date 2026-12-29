//! `similar(embedding, cosine, max_rows = 20)` on `#[resource(..)]`: the
//! action `GET /<path>/{id}/similar`, the rows the list shows ordered by
//! their distance to the object (`zeste::api::resource::similar`, zeste's
//! feature `vector`); `semantic(..)`, the same arguments: `GET
//! /<path>/semantic?q=…`, ordered by their distance to a text's vector.
//!
//! The candidates are the mode's rows: a resource whose rows are not
//! restricted (no mode, no `query`) says so with `public`, or the derive
//! refuses it.

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::meta::ParseNestedMeta;
use syn::{Error, Ident, LitInt, Result};

use super::ResourceDef;

/// What `similar(..)` says.
pub(super) struct SimilarArgs {
    column: Ident,
    distance: Ident,
    max_rows: Option<LitInt>,
    /// `public`: the resource shows every row, on purpose.
    public: bool,
    span: Span,
}

/// The distances, as `Distance`'s variants.
const DISTANCES: [(&str, &str); 4] = [
    ("l2", "L2"),
    ("cosine", "Cosine"),
    ("inner_product", "InnerProduct"),
    ("l1", "L1"),
];

/// `similar(column, distance, max_rows = N, public)`.
pub(super) fn parse(meta: &ParseNestedMeta) -> Result<SimilarArgs> {
    if !cfg!(feature = "vector") {
        return Err(meta.error(
            "`similar(..)` and `semantic(..)` need zeste's feature `vector`: `zeste = { version = \"…\", features = [\"vector\"] }`",
        ));
    }
    let span = meta.path.require_ident()?.span();
    let content;
    syn::parenthesized!(content in meta.input);
    let column: Ident = content.parse()?;
    content.parse::<syn::Token![,]>()?;
    let distance: Ident = content.parse()?;
    if !DISTANCES.iter().any(|(d, _)| distance == d) {
        return Err(Error::new(
            distance.span(),
            "`similar`'s distance is `l2`, `cosine`, `inner_product` or `l1`",
        ));
    }
    let (mut max_rows, mut public) = (None, false);
    while content.parse::<Option<syn::Token![,]>>()?.is_some() && !content.is_empty() {
        let key: Ident = content.parse()?;
        if key == "max_rows" {
            content.parse::<syn::Token![=]>()?;
            max_rows = Some(content.parse()?);
        } else if key == "public" {
            public = true;
        } else {
            return Err(Error::new(
                key.span(),
                "expected `max_rows = …` or `public`",
            ));
        }
    }
    Ok(SimilarArgs {
        column,
        distance,
        max_rows,
        public,
        span,
    })
}

/// The candidates are the mode's rows: unrestricted ones are said so.
pub(super) fn check(resource: &ResourceDef) -> Result<()> {
    let restricted = resource.args.mode.is_some() || resource.args.query.is_some();
    for (name, args) in [
        ("similar", &resource.args.similar),
        ("semantic", &resource.args.semantic),
    ] {
        let Some(args) = args else { continue };
        if !restricted && !args.public {
            return Err(Error::new(
                args.span,
                format!(
                    "`{name}` answers the rows the list shows this user, and this resource shows \
                     every row to whoever may list it: restrict them (`mode`, `query`), or say \
                     `{name}(.., public)`"
                ),
            ));
        }
    }
    Ok(())
}

/// The actions `similar` and `semantic`, pushed on `actions` in `fn
/// actions`.
pub(super) fn actions(resource: &ResourceDef) -> Option<TokenStream> {
    let similar = resource
        .args
        .similar
        .as_ref()
        .map(|a| action(resource, a, "similar"));
    let semantic = resource
        .args
        .semantic
        .as_ref()
        .map(|a| action(resource, a, "semantic"));
    (similar.is_some() || semantic.is_some()).then(|| quote!(#similar #semantic))
}

/// One of them: its function, then its `Action`.
fn action(resource: &ResourceDef, similar: &SimilarArgs, kind: &str) -> TokenStream {
    let (name, model, column) = (&resource.name, &resource.model, &similar.column);
    let api = quote!(::zeste::api);
    let module = Ident::new(kind, similar.span);
    let run = format_ident!("__zeste_{kind}");
    let variant = DISTANCES
        .iter()
        .find(|(d, _)| similar.distance == d)
        .map_or_else(
            || Ident::new("Cosine", similar.span),
            |(_, v)| Ident::new(v, similar.distance.span()),
        );
    let max_rows = match &similar.max_rows {
        Some(n) => quote!(#n),
        None => quote!(20),
    };
    quote! {
        fn #run<'a>(
            ctx: &'a #api::Ctx,
            input: #api::ActionInput<#name>,
        ) -> #api::BoxFuture<'a, ::core::result::Result<::zeste::__private::serde_json::Value, #api::ApiError>> {
            ::std::boxed::Box::pin(#api::resource::#module::run(
                ctx,
                input,
                #api::resource::similar::Similar {
                    column: #model::#column(),
                    value: |row: &#model| #api::resource::similar::Held::held(&row.#column),
                    distance: ::zeste::query::vector::Distance::#variant,
                    max_rows: #max_rows,
                },
            ))
        }
        actions.push(#api::resource::#module::action::<#name>(#run));
    }
}
