//! What a value may be besides its type, as the attributes say it
//! (`max_length = 254`, `min = 0`, `format = "email"`), for a field of
//! `#[derive(JsonSchema)]`; and a `format` alone, for a column, an input's
//! field and an output's. Written as `zeste::api::openapi::Limits`.

use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::meta::ParseNestedMeta;
use syn::spanned::Spanned as _;
use syn::{Error, Lit, LitInt, LitStr, Result, Token, Type};

/// The words `format` takes, each with its variant of
/// `zeste::api::openapi::Format`, and whether it is a text's.
const FORMATS: [(&str, &str, bool); 3] = [
    ("email", "Email", true),
    ("uri", "Uri", true),
    ("money-cents", "MoneyCents", false),
];

/// A `format`: its place in [`FORMATS`], and where it is written.
#[derive(Clone)]
pub(crate) struct Format {
    at: usize,
    pub(crate) span: Span,
}

impl Format {
    /// `format = "email"`, one of the words known.
    pub(crate) fn parse(meta: &ParseNestedMeta) -> Result<Format> {
        Format::of(&meta.value()?.parse()?)
    }

    /// The format a word names.
    pub(crate) fn of(word: &LitStr) -> Result<Format> {
        let given = word.value();
        match FORMATS.iter().position(|(known, ..)| *known == given) {
            Some(at) => Ok(Format {
                at,
                span: word.span(),
            }),
            None => Err(Error::new(
                word.span(),
                format!(
                    "unknown format `{given}`: expected `email`, `uri` (checked), or \
                     `money-cents` (an amount in cents, said to the screens)"
                ),
            )),
        }
    }

    /// Its word.
    pub(crate) fn word(&self) -> &'static str {
        FORMATS[self.at].0
    }

    /// Is a value held to it?
    pub(crate) fn checked(&self) -> bool {
        FORMATS[self.at].2
    }

    /// `zeste::api::openapi::Format::Email`.
    pub(crate) fn tokens(&self) -> TokenStream {
        let variant = syn::Ident::new(FORMATS[self.at].1, self.span);
        quote!(::zeste::api::openapi::Format::#variant)
    }

    /// The statement that refuses a type the format is not for.
    pub(crate) fn kind(&self, ty: &Type) -> TokenStream {
        match self.checked() {
            true => asserted("TextLimits", ty),
            false => asserted("WholeLimits", ty),
        }
    }
}

/// A statement that compiles when `ty` takes the limits of `kind`.
fn asserted(kind: &str, ty: &Type) -> TokenStream {
    let kind = syn::Ident::new(kind, Span::call_site());
    quote_spanned! {ty.span()=> {
        fn limited<T: ?::core::marker::Sized + ::zeste::api::openapi::limits::#kind>() {}
        limited::<#ty>();
    }}
}

/// The bound of a number, as it is written.
enum Bound {
    Int(i64),
    Float(f64),
}

impl Bound {
    /// `-12`, `0.5`.
    fn parse(meta: &ParseNestedMeta) -> Result<Bound> {
        let input = meta.value()?;
        let minus = input.parse::<Option<Token![-]>>()?.is_some();
        let lit: Lit = input.parse()?;
        let sign = if minus { "-" } else { "" };
        let wrong = || Error::new(lit.span(), "expected a number: `min = 0`, `max = 99.5`");
        match &lit {
            Lit::Int(n) => match format!("{sign}{}", n.base10_digits()).parse() {
                Ok(n) => Ok(Bound::Int(n)),
                Err(_) => Err(wrong()),
            },
            Lit::Float(n) => match format!("{sign}{}", n.base10_digits()).parse() {
                Ok(n) => Ok(Bound::Float(n)),
                Err(_) => Err(wrong()),
            },
            _ => Err(wrong()),
        }
    }

    fn value(&self) -> f64 {
        match self {
            Bound::Int(n) => *n as f64,
            Bound::Float(n) => *n,
        }
    }

    fn tokens(&self) -> TokenStream {
        let bound = quote!(::zeste::api::openapi::limits::Bound);
        match self {
            Bound::Int(n) => quote!(#bound::Int(#n)),
            Bound::Float(n) => quote!(#bound::Float(#n)),
        }
    }
}

/// The limits of a field, as read.
#[derive(Default)]
pub(crate) struct Limits {
    max_length: Option<LitInt>,
    min_length: Option<LitInt>,
    min: Option<Bound>,
    max: Option<Bound>,
    format: Option<Format>,
    /// Where the last one is written.
    span: Option<Span>,
}

impl Limits {
    /// One of the keys, read; `false` for another.
    pub(crate) fn key(&mut self, meta: &ParseNestedMeta) -> Result<bool> {
        let key = |name: &str| meta.path.is_ident(name);
        if key("max_length") {
            self.max_length = Some(meta.value()?.parse()?);
        } else if key("min_length") {
            self.min_length = Some(meta.value()?.parse()?);
        } else if key("min") {
            self.min = Some(Bound::parse(meta)?);
        } else if key("max") {
            self.max = Some(Bound::parse(meta)?);
        } else if key("format") {
            self.format = Some(Format::parse(meta)?);
        } else {
            return Ok(false);
        }
        self.span = Some(meta.path.span());
        Ok(true)
    }

    /// Where the limits are written, when there are any.
    pub(crate) fn span(&self) -> Option<Span> {
        self.span
    }

    /// Is a value held to one of them?
    pub(crate) fn checked(&self) -> bool {
        self.length() || self.bounded() || self.format.as_ref().is_some_and(Format::checked)
    }

    fn length(&self) -> bool {
        self.max_length.is_some() || self.min_length.is_some()
    }

    fn bounded(&self) -> bool {
        self.min.is_some() || self.max.is_some()
    }

    /// No value can be refused by both its bounds.
    pub(crate) fn coherent(&self) -> Result<()> {
        let length = |n: &Option<LitInt>| n.as_ref().map(LitInt::base10_parse::<usize>).transpose();
        let crossed = match (length(&self.min_length)?, length(&self.max_length)?) {
            (Some(low), Some(high)) => low > high,
            _ => false,
        } || matches!((&self.min, &self.max),
            (Some(low), Some(high)) if low.value() > high.value());
        match (crossed, self.span) {
            (true, Some(span)) => Err(Error::new(
                span,
                "no value fits: the smallest allowed is larger than the largest",
            )),
            _ => Ok(()),
        }
    }

    /// The statements that refuse a type the limits are not for.
    pub(crate) fn kinds(&self, ty: &Type) -> TokenStream {
        let length = self.length().then(|| asserted("TextLimits", ty));
        let bounds = self.bounded().then(|| asserted("NumberLimits", ty));
        let format = self.format.as_ref().map(|format| format.kind(ty));
        quote!(#length #bounds #format)
    }

    /// `zeste::api::openapi::Limits { .. }`.
    pub(crate) fn tokens(&self) -> TokenStream {
        let some = |value: Option<TokenStream>| match value {
            Some(value) => quote!(::core::option::Option::Some(#value)),
            None => quote!(::core::option::Option::None),
        };
        let max_length = some(self.max_length.as_ref().map(|n| quote!(#n)));
        let min_length = some(self.min_length.as_ref().map(|n| quote!(#n)));
        let min = some(self.min.as_ref().map(Bound::tokens));
        let max = some(self.max.as_ref().map(Bound::tokens));
        let format = some(self.format.as_ref().map(Format::tokens));
        quote!(::zeste::api::openapi::Limits {
            max_length: #max_length,
            min_length: #min_length,
            min: #min,
            max: #max,
            format: #format,
        })
    }
}
