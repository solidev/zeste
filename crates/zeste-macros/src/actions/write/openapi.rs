//! What the OpenAPI document says of an action's answer and body: each a
//! function of its own that writes the type's schema, with a `const`
//! check that the type is not any JSON (`serde_json::Value`), which the
//! document cannot describe.

use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::Result;
use syn::spanned::Spanned;

use super::{Action, Params};
use crate::actions::answer::answer_type;

impl Action<'_> {
    /// Its answer described by its type's schema, which it must have: the
    /// `T` of `Result<T, ApiError>`, named in a function of its own.
    pub(super) fn answer(&self, output: &syn::ReturnType) -> Result<TokenStream> {
        let (api, private) = (quote!(::zeste::api), quote!(::zeste::__private));
        let ty = answer_type(output, self.host)?;
        if self.file {
            let media_type = self.documented_type();
            return Ok(quote_spanned! {ty.span()=> {
                fn answer(
                    _: &mut #api::openapi::Components,
                ) -> #private::serde_json::Value {
                    #api::download::file_schema(#media_type)
                }
                answer
            }});
        }
        let file = format!(
            "the action `{}` answers a file under another name: write its return type \
             `Result<Download, ApiError>`, zeste then sends it as a file",
            self.name
        );
        let any = format!(
            "the action `{}` answers any JSON (`serde_json::Value`), which the OpenAPI \
             document cannot describe: answer a type that derives `JsonSchema`, or say it is \
             free-form with `zeste::api::AnyJson`",
            self.name
        );
        let events = match self.args.sse {
            true => quote!(),
            false => {
                let unsaid = format!(
                    "the action `{}` answers events (`Sse<T>`): mark it `#[action(GET, sse)]`, \
                     its events are then sent as they come",
                    self.name
                );
                quote!(
                    const _: () =
                        ::core::assert!(!<#ty as #api::openapi::JsonSchema>::EVENTS, #unsaid);
                )
            }
        };
        Ok(quote_spanned! {ty.span()=> {
            fn answer(
                components: &mut #api::openapi::Components,
            ) -> #private::serde_json::Value {
                #events
                const _: () = ::core::assert!(!<#ty as #api::openapi::JsonSchema>::FILE, #file);
                const _: () = ::core::assert!(!<#ty as #api::openapi::JsonSchema>::ANY_JSON, #any);
                <#ty as #api::openapi::JsonSchema>::schema(components)
            }
            answer
        }})
    }

    /// Its body, described as serde reads it (required unless an
    /// `Option`); `None` without a `#[body]`.
    pub(super) fn body(&self, params: &Params) -> TokenStream {
        let (api, private) = (quote!(::zeste::api), quote!(::zeste::__private));
        let Some(ty) = &params.body else {
            return quote!(::core::option::Option::None);
        };
        let any = format!(
            "the action `{}` reads any JSON (`serde_json::Value`), which the \
             OpenAPI document cannot describe: read a type that derives \
             `Deserialize` and `JsonSchema`, or say it is free-form with \
             `zeste::api::AnyJson`",
            self.name
        );
        let required = crate::util::inner(ty, "Option").is_none();
        quote_spanned! {ty.span()=> ::core::option::Option::Some(#api::ActionBody {
            schema: {
                fn body(
                    components: &mut #api::openapi::Components,
                ) -> #private::serde_json::Value {
                    const _: () = ::core::assert!(!<#ty as #api::openapi::JsonSchema>::ANY_JSON, #any);
                    <#ty as #api::openapi::JsonSchema>::read_schema(components)
                }
                body
            },
            required: #required,
        })}
    }
}
