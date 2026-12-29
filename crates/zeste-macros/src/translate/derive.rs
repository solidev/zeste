//! `#[derive(Translate)]`: an enum of messages (a variant each) or a
//! struct (one message), each said by `#[msg(..)]`, its fields the
//! values; `text(lang)` gives it in a language, checked as `tr!` is.

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::{Attribute, DeriveInput, Error, Fields, Ident, LitStr, Result, Token};

use super::emit::Out;
use super::message::{Key, Message, Value, checked_id};

const SHAPE: &str = "a message is `#[msg(\"text\")]`, with `plural = \"…\"`, `count = field`, \
                     `ctx = \"…\"` as needed, or `#[msg(id = \"a.b\")]`";

/// The derive.
pub fn derive(input: DeriveInput) -> Result<TokenStream> {
    let lang = quote!(__tr_lang);
    let mut tracked = TokenStream::new();
    let arms = match &input.data {
        syn::Data::Enum(data) => {
            let mut arms = Vec::new();
            for variant in &data.variants {
                let ident = &variant.ident;
                let message = message(&variant.attrs, &variant.fields, variant.ident.span())?;
                let (files, body) = super::expand(&message, Out::Cow, &lang)?;
                tracked = files;
                let pattern = pattern(quote!(Self::#ident), &variant.fields);
                arms.push(quote!(#pattern => #body,));
            }
            arms
        }
        syn::Data::Struct(data) => {
            let message = message(&input.attrs, &data.fields, input.ident.span())?;
            let (files, body) = super::expand(&message, Out::Cow, &lang)?;
            tracked = files;
            let pattern = pattern(quote!(Self), &data.fields);
            vec![quote!(#pattern => #body,)]
        }
        syn::Data::Union(_) => {
            return Err(Error::new(
                input.ident.span(),
                "`Translate` is derived on an enum of messages or a struct",
            ));
        }
    };
    let name = &input.ident;
    let (generics, types, bounds) = input.generics.split_for_impl();
    let translate = quote!(::zeste::query::translate::Translate);
    let message = into_message(&input);
    Ok(quote! {
        #tracked
        #message
        impl #generics #translate for #name #types #bounds {
            #[allow(unused_variables)]
            fn text(
                &self,
                lang: impl ::zeste::query::translate::HasLanguage,
            ) -> ::std::borrow::Cow<'static, str> {
                let __tr_lang = &lang;
                match self { #(#arms)* }
            }
        }
    })
}

/// `From<T> for zeste::api::Message`: an application's message held by an
/// error, written in the request's language. Not for a type with
/// parameters, nor for zeste's own `Msg` (in zeste-api, held as it is).
fn into_message(input: &DeriveInput) -> TokenStream {
    let in_zeste_api = std::env::var("CARGO_CRATE_NAME").is_ok_and(|c| c == "zeste_api");
    if in_zeste_api || !input.generics.params.is_empty() {
        return TokenStream::new();
    }
    let (name, api) = (&input.ident, quote!(::zeste::api));
    quote! {
        impl ::core::convert::From<#name> for #api::Message {
            fn from(message: #name) -> #api::Message {
                #api::Message::translated(message)
            }
        }
    }
}

/// The pattern that binds each named field to its value's binding.
fn pattern(path: TokenStream, fields: &Fields) -> TokenStream {
    match fields {
        Fields::Named(named) => {
            let bound = named.named.iter().map(|f| {
                let ident = f.ident.as_ref().expect("a named field");
                let binding = super::binding(ident);
                quote!(#ident: #binding)
            });
            quote!(#path { #(#bound),* })
        }
        Fields::Unnamed(_) => quote!(#path(..)),
        Fields::Unit => path,
    }
}

/// The message of a variant or a struct: its `#[msg(..)]`, its named
/// fields as values.
fn message(attrs: &[Attribute], fields: &Fields, span: Span) -> Result<Message> {
    let attr = attrs
        .iter()
        .find(|a| a.path().is_ident("msg"))
        .ok_or_else(|| Error::new(span, format!("each message says its text: {SHAPE}")))?;
    let said: Said = attr.parse_args()?;
    let values = fields
        .iter()
        .filter_map(|f| f.ident.clone())
        .map(|name| Value {
            expr: quote!(#name),
            name,
        })
        .collect();
    Ok(Message {
        context: said.context,
        key: said.key,
        values,
        span: attr.span_of_args(),
        count: said.count,
        fields: true,
    })
}

/// What `#[msg(..)]` says.
struct Said {
    key: Key,
    context: Option<LitStr>,
    count: Option<Ident>,
}

impl Parse for Said {
    fn parse(input: ParseStream) -> Result<Said> {
        let mut text: Option<LitStr> = None;
        let (mut id, mut plural, mut context, mut count) = (None, None, None, None);
        while !input.is_empty() {
            if input.peek(LitStr) && text.is_none() {
                text = Some(input.parse()?);
            } else {
                let name: Ident = input.parse().map_err(|e| Error::new(e.span(), SHAPE))?;
                input.parse::<Token![=]>()?;
                match name.to_string().as_str() {
                    "id" => id = Some(checked_id(input.parse()?)?),
                    "plural" => plural = Some(input.parse()?),
                    "ctx" => context = Some(input.parse()?),
                    "count" => count = Some(input.parse()?),
                    _ => return Err(Error::new(name.span(), SHAPE)),
                }
            }
            if !input.is_empty() {
                input.parse::<Token![,]>()?;
            }
        }
        let key = match (text, id, plural) {
            (Some(singular), None, plural) => Key::Text { singular, plural },
            (None, Some(id), None) => Key::Id(id),
            (None, Some(_), Some(_)) => {
                return Err(input.error(
                    "an id has no `plural`: a counted id is `#[msg(id = \"…\", count = field)]`",
                ));
            }
            _ => return Err(input.error(SHAPE)),
        };
        Ok(Said {
            key,
            context,
            count,
        })
    }
}

/// The span of an attribute's arguments, for its message's mistakes.
trait ArgsSpan {
    fn span_of_args(&self) -> Span;
}

impl ArgsSpan for Attribute {
    fn span_of_args(&self) -> Span {
        match &self.meta {
            syn::Meta::List(list) => list.delimiter.span().join(),
            _ => self.pound_token.span,
        }
    }
}
