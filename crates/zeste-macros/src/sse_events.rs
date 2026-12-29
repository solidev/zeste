//! `#[derive(SseEvents)]`: an enum of server-sent events, each variant an
//! event's name (in snake case, or `#[sse(name = "…")]`) and its value the
//! event's data.
//!
//! It writes `Serialize` (a variant as serde writes one of an enum named
//! `zeste::api::sse::EVENTS`, which `Sse<T>` tells apart: the name on
//! `event:`, the value alone on `data:`) and `JsonSchema` (a `oneOf` of
//! the values, and their names for the document's `x-sse-events`).

use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{DeriveInput, Error, Fields, Ident, LitStr, Result};

/// One event: its variant, its name, its value's type (none for a
/// variant without one).
struct Event {
    variant: Ident,
    name: String,
    value: Option<syn::Type>,
}

/// The derive.
pub fn expand(input: DeriveInput) -> Result<TokenStream> {
    let syn::Data::Enum(data) = &input.data else {
        return Err(Error::new(
            input.ident.span(),
            "`SseEvents` is derived on an enum, a variant per event: \
             `enum JobEvent { Progress(Progress), Done }`",
        ));
    };
    if !input.generics.params.is_empty() {
        return Err(Error::new(
            input.generics.span(),
            "an enum of events has no generic parameters: its events are the document's",
        ));
    }
    if data.variants.is_empty() {
        return Err(Error::new(
            input.ident.span(),
            "an enum of events has a variant per event: this one has none",
        ));
    }
    let mut events: Vec<Event> = Vec::new();
    for variant in &data.variants {
        let event = event(variant)?;
        if events.iter().any(|e| e.name == event.name) {
            return Err(Error::new(
                variant.ident.span(),
                format!(
                    "two events are named `{}`: rename one with `#[sse(name = \"…\")]`",
                    event.name
                ),
            ));
        }
        events.push(event);
    }
    Ok(emit(&input.ident, &events))
}

/// A variant read: one value or none, its name.
fn event(variant: &syn::Variant) -> Result<Event> {
    let value = match &variant.fields {
        Fields::Unit => None,
        Fields::Unnamed(fields) if fields.unnamed.len() == 1 => Some(fields.unnamed[0].ty.clone()),
        fields => {
            return Err(Error::new(
                fields.span(),
                "an event is a variant with one value or none (`Progress(Progress)`, `Done`): \
                 put its fields in a struct of their own",
            ));
        }
    };
    let name = match named(&variant.attrs)? {
        Some(name) => name,
        None => crate::choices::snake(&variant.ident.to_string()),
    };
    Ok(Event {
        variant: variant.ident.clone(),
        name,
        value,
    })
}

/// `#[sse(name = "…")]`, checked: a name the protocol carries.
fn named(attrs: &[syn::Attribute]) -> Result<Option<String>> {
    let mut name = None;
    for attr in attrs.iter().filter(|a| a.path().is_ident("sse")) {
        attr.parse_nested_meta(|meta| {
            if !meta.path.is_ident("name") {
                return Err(meta.error("expected `name = \"…\"`, the event's name"));
            }
            let lit: LitStr = meta.value()?.parse()?;
            let value = lit.value();
            if value.is_empty() || value.contains(char::is_whitespace) {
                return Err(Error::new(
                    lit.span(),
                    "an event's name is one word: not empty, no space nor line break",
                ));
            }
            name = Some(value);
            Ok(())
        })?;
    }
    Ok(name)
}

/// `Serialize` and `JsonSchema`.
fn emit(ident: &Ident, events: &[Event]) -> TokenStream {
    let (api, private) = (quote!(::zeste::api), quote!(::zeste::__private));
    let serde = quote!(#private::serde);
    let arms = events.iter().enumerate().map(|(index, event)| {
        let (variant, name, index) = (&event.variant, &event.name, index as u32);
        match event.value {
            Some(_) => quote! {
                Self::#variant(value) => serializer.serialize_newtype_variant(
                    #api::sse::EVENTS, #index, #name, value),
            },
            None => quote! {
                Self::#variant => serializer.serialize_unit_variant(#api::sse::EVENTS, #index, #name),
            },
        }
    });
    let schemas = events.iter().map(|event| {
        let name = &event.name;
        let schema = match &event.value {
            Some(ty) => quote_spanned! {ty.span()=>
                <#ty as #api::openapi::JsonSchema>::schema(components)
            },
            None => quote!(#private::serde_json::json!({ "type": "null" })),
        };
        quote!((#name, #schema))
    });
    let span = Span::call_site();
    quote_spanned! {span=>
        impl #serde::Serialize for #ident {
            fn serialize<S: #serde::Serializer>(
                &self,
                serializer: S,
            ) -> ::core::result::Result<S::Ok, S::Error> {
                match self { #(#arms)* }
            }
        }

        impl #api::openapi::JsonSchema for #ident {
            fn schema(components: &mut #api::openapi::Components) -> #private::serde_json::Value {
                #api::sse::events_schema(::std::vec![#(#schemas),*])
            }

            const EVENTS: bool = true;
        }
    }
}
