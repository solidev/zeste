//! `answers(409, 422 = CompileErrors)` on an action, or on a resource for
//! its writes: the statuses it may
//! answer besides its success and zeste's own refusals, for the OpenAPI
//! document. Each is a refusal (`4xx`, or `5xx` but `500`), written once; a
//! bare one is described with zeste's `Error` schema, one with a type by
//! the type's.
//!
//! [`parse`] reads the list, [`checked`] refuses a bare status zeste
//! documents already for this action, [`tokens`] writes the entry's
//! `answers`.

use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{Error, Result};

use super::ActionArgs;

/// One status of `answers(..)`.
#[derive(Clone)]
pub struct Declared {
    pub status: u16,
    /// `422 = CompileErrors`: the type its body is.
    pub ty: Option<syn::Type>,
    /// Where its status is written.
    pub span: Span,
}

/// Whose `answers(..)` it is: what the sentences call it.
#[derive(Clone, Copy, PartialEq)]
pub enum Of {
    Action,
    Resource,
}

impl Of {
    fn name(self) -> &'static str {
        match self {
            Of::Action => "action",
            Of::Resource => "resource",
        }
    }
}

/// Reads `answers(..)`: statuses, each a refusal, once.
pub fn parse(meta: &syn::meta::ParseNestedMeta, of: Of) -> Result<Vec<Declared>> {
    let content;
    syn::parenthesized!(content in meta.input);
    let mut declared: Vec<Declared> = Vec::new();
    while !content.is_empty() {
        let lit: syn::LitInt = content.parse()?;
        let status: u16 = lit.base10_parse()?;
        refusal(status, lit.span(), of)?;
        if declared.iter().any(|d| d.status == status) {
            return Err(Error::new(
                lit.span(),
                format!("`answers(..)` names the status {status} twice"),
            ));
        }
        let ty = match content.peek(syn::Token![=]) {
            true => {
                content.parse::<syn::Token![=]>()?;
                Some(content.parse::<syn::Type>()?)
            }
            false => None,
        };
        let span = lit.span();
        declared.push(Declared { status, ty, span });
        if content.is_empty() {
            break;
        }
        content.parse::<syn::Token![,]>()?;
    }
    if declared.is_empty() {
        return Err(meta.error(format!(
            "`answers(..)` names the statuses the {} may refuse with: `answers(409, 422)`",
            of.name()
        )));
    }
    Ok(declared)
}

/// A status `answers(..)` may name: a refusal, but `500`.
fn refusal(status: u16, span: Span, of: Of) -> Result<()> {
    if status == 500 {
        return Err(Error::new(
            span,
            format!(
                "`answers(500)`: every operation may fail with a 500, the document does not list \
                 it; name the statuses the {} itself refuses with",
                of.name()
            ),
        ));
    }
    if !(400..600).contains(&status) {
        let success = match of {
            Of::Action => "an action answers its success with `status = …`",
            Of::Resource => "zeste answers a write's success itself",
        };
        return Err(Error::new(
            span,
            format!(
                "`answers({status})`: {success}; `answers(..)` names the refusals it may answer, \
                 a 4xx or a 5xx"
            ),
        ));
    }
    Ok(())
}

/// A bare status zeste documents already for this action is refused: its
/// `400`–`404`, a file GET's `416`, the `413` of an action with its own
/// body limit or `Uploads`, the `429` of an action with its own
/// throttle. With a type, it replaces zeste's description.
pub fn checked(args: &ActionArgs, file: bool, name: &str) -> Result<()> {
    for declared in args.answers.iter().filter(|d| d.ty.is_none()) {
        let why = match declared.status {
            400..=404 => "zeste documents it for every action",
            413 if args.body_limit.is_some() || args.parts.is_some() => {
                "zeste documents it for an action with a `body_limit` of its own or `Uploads`"
            }
            416 if file && args.method == "GET" => {
                "zeste documents it for a GET that answers a file"
            }
            429 if args.throttle.as_ref().is_some_and(|t| t.counts()) => {
                "zeste documents it for an action with a `throttle(..)` of its own"
            }
            _ => continue,
        };
        let status = declared.status;
        return Err(Error::new(
            declared.span,
            format!(
                "`answers({status})`: {why}; remove it, or give the type of the action `{name}`'s \
                 own body, `{status} = MyError`, which replaces zeste's description"
            ),
        ));
    }
    Ok(())
}

/// `answers(..)` on the resource `name`, which `writes` or not: a bare
/// status zeste documents for every write is refused, and a list on a
/// resource that only reads.
pub fn checked_on_writes(declared: &[Declared], writes: bool, name: &str) -> Result<()> {
    let Some(first) = declared.first() else {
        return Ok(());
    };
    if !writes {
        return Err(Error::new(
            first.span,
            format!(
                "`answers(..)` on a resource names what its writes refuse with, and `{name}` \
                 has no write: give it an `input` or a `delete`, or say it on its action"
            ),
        ));
    }
    match declared
        .iter()
        .find(|d| d.ty.is_none() && (400..=404).contains(&d.status))
    {
        None => Ok(()),
        Some(d) => Err(Error::new(
            d.span,
            format!(
                "`answers({status})`: zeste documents it for every write; remove it, or give the \
                 type of the resource `{name}`'s own body, `{status} = MyError`, which is added \
                 to zeste's",
                status = d.status
            ),
        )),
    }
}

/// The entry's `answers`: a `&'static [ActionAnswer]`, a typed status's
/// schema a function of its own (checked not to be any JSON).
pub fn tokens(declared: &[Declared], of: Of, name: &str) -> TokenStream {
    let (api, private) = (quote!(::zeste::api), quote!(::zeste::__private));
    let answers = declared.iter().map(|d| {
        let status = d.status;
        let schema = match &d.ty {
            None => quote!(::core::option::Option::None),
            Some(ty) => {
                let any = format!(
                    "the {} `{name}` answers any JSON (`serde_json::Value`) with a {status}, \
                     which the OpenAPI document cannot describe: give a type that derives \
                     `JsonSchema`, or say it is free-form with `zeste::api::AnyJson`",
                    of.name()
                );
                quote_spanned! {ty.span()=> ::core::option::Option::Some({
                    fn schema(
                        components: &mut #api::openapi::Components,
                    ) -> #private::serde_json::Value {
                        const _: () = ::core::assert!(!<#ty as #api::openapi::JsonSchema>::ANY_JSON, #any);
                        <#ty as #api::openapi::JsonSchema>::schema(components)
                    }
                    schema as fn(&mut #api::openapi::Components) -> #private::serde_json::Value
                })}
            }
        };
        quote!(#api::ActionAnswer { status: #status, schema: #schema })
    });
    quote! {{
        const ANSWERS: &[#api::ActionAnswer] = &[#(#answers),*];
        ANSWERS
    }}
}
