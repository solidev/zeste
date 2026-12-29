//! `#[derive(TextChoices)]`: an enum whose variants are the values a text
//! column may hold, each with its label; one variant may keep the other
//! values (`#[choice(other)] Other(String)`).
//!
//! [`expand`] reads the enum into a [`ChoicesDef`] (each variant's
//! `#[choice(..)]` here), checks it, then `emit.rs` writes its items.

mod emit;

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Error, Fields, LitStr, Result, Token};

/// `#[derive(TextChoices)]`: the enum read, checked, then its items
/// written.
pub fn expand(input: DeriveInput) -> Result<TokenStream> {
    let def = ChoicesDef::parse(&input, Unsaid::Refused)?;
    def.check()?;
    Ok(def.emit())
}

/// An enum of choices, as its derive reads it (and `#[derive(Levels)]`'s).
pub(crate) struct ChoicesDef {
    /// The enum's name.
    name: syn::Ident,
    /// Where the enum is written: the error of one without choices.
    span: Span,
    variants: Vec<Variant>,
    /// The PostgreSQL enumerated type the values are held in
    /// (`#[derive(EnumType)]`); `None`: a text.
    pub(crate) enum_type: Option<String>,
}

/// What a variant without `#[choice(..)]` is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unsaid {
    /// An error: every choice says its value (`TextChoices`).
    Refused,
    /// Its name in capitals (`Write`: `"WRITE"`, `Levels`).
    Capitals,
    /// Its name in snake case (`InProgress`: `"in_progress"`, `EnumType`).
    Snake,
}

impl Unsaid {
    /// The derive that reads it, for its errors.
    fn derive(self) -> &'static str {
        match self {
            Unsaid::Refused => "TextChoices",
            Unsaid::Capitals => "Levels",
            Unsaid::Snake => "EnumType",
        }
    }
}

/// One variant: a choice, or the one that keeps the other values.
enum Variant {
    Choice {
        ident: syn::Ident,
        value: LitStr,
        label: String,
        /// `ctx = ".."`: the label's context in the crate's catalogue
        /// (read with zeste's feature `translate` only).
        #[cfg_attr(not(feature = "translate"), allow(dead_code))]
        context: Option<LitStr>,
    },
    Other(syn::Ident),
}

impl ChoicesDef {
    /// The enum and its variants; it is an enum without parameters.
    /// `unsaid`: what a variant without `#[choice(..)]` is.
    pub(crate) fn parse(input: &DeriveInput, unsaid: Unsaid) -> Result<Self> {
        let Data::Enum(data) = &input.data else {
            return Err(Error::new(
                input.span(),
                format!(
                    "`{}` is derived on an enum: one variant per choice",
                    unsaid.derive()
                ),
            ));
        };
        if !input.generics.params.is_empty() {
            return Err(Error::new(
                input.generics.span(),
                format!("`{}` is for an enum without parameters", unsaid.derive()),
            ));
        }
        let variants = data
            .variants
            .iter()
            .map(|v| variant(v, unsaid))
            .collect::<Result<Vec<_>>>()?;
        Ok(ChoicesDef {
            name: input.ident.clone(),
            span: input.span(),
            variants,
            enum_type: None,
        })
    }

    /// One variant at most keeps the other values; one at least is a
    /// choice.
    pub(crate) fn check(&self) -> Result<()> {
        let mut others = self.others();
        others.next();
        if let Some(second) = others.next() {
            return Err(Error::new(
                second.span(),
                "one variant keeps the other values, not two",
            ));
        }
        if self.choices().is_empty() {
            return Err(Error::new(self.span, "an enum of choices has at least one"));
        }
        Ok(())
    }

    /// The variants that keep the other values (one, `check` makes sure).
    pub(crate) fn others(&self) -> impl Iterator<Item = &syn::Ident> {
        self.variants.iter().filter_map(|v| match v {
            Variant::Other(ident) => Some(ident),
            Variant::Choice { .. } => None,
        })
    }

    /// The choices' labels, as translations read them (zeste's feature
    /// `translate`).
    #[cfg(feature = "translate")]
    pub(crate) fn labels(&self) -> Vec<crate::translate::Label<'_>> {
        self.variants
            .iter()
            .filter_map(|v| match v {
                Variant::Choice {
                    ident,
                    label,
                    context,
                    ..
                } => Some(crate::translate::Label {
                    ident,
                    label,
                    context: context.as_ref(),
                }),
                Variant::Other(_) => None,
            })
            .collect()
    }

    /// The choices, in order: each variant's name, value and label.
    pub(crate) fn choices(&self) -> Vec<(&syn::Ident, &LitStr, &String)> {
        self.variants
            .iter()
            .filter_map(|v| match v {
                Variant::Choice {
                    ident,
                    value,
                    label,
                    ..
                } => Some((ident, value, label)),
                Variant::Other(_) => None,
            })
            .collect()
    }
}

/// `Tarif client` for `TarifClient`: a label for a choice that gives none.
fn spaced(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_uppercase() && i > 0 {
            out.push(' ');
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// `in_progress` for `InProgress`: a value for a choice that gives none.
pub(crate) fn snake(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_uppercase() && i > 0 {
            out.push('_');
        }
        out.extend(c.to_lowercase());
    }
    out
}

/// A variant and its `#[choice("value", "Label")]` or `#[choice(other)]`;
/// without one, what `unsaid` says.
fn variant(variant: &syn::Variant, unsaid: Unsaid) -> Result<Variant> {
    let ident = variant.ident.clone();
    let attr = variant.attrs.iter().find(|a| a.path().is_ident("choice"));
    if attr.is_none() && unsaid != Unsaid::Refused {
        if !matches!(variant.fields, Fields::Unit) {
            let what = match unsaid {
                Unsaid::Capitals => "a level is a variant without fields",
                _ => "a value of an enumerated type is a variant without fields",
            };
            return Err(Error::new(variant.fields.span(), what));
        }
        let name = ident.to_string();
        let value = match unsaid {
            Unsaid::Capitals => name.to_uppercase(),
            _ => snake(&name),
        };
        let value = LitStr::new(&value, ident.span());
        let label = spaced(&ident.to_string());
        return Ok(Variant::Choice {
            ident,
            value,
            label,
            context: None,
        });
    }
    let Some(attr) = attr else {
        return Err(Error::new(
            variant.span(),
            "a choice says its value: #[choice(\"value\", \"Label\")] (the label is optional), or \
             #[choice(other)] on the variant that keeps the other values",
        ));
    };
    let other = attr.parse_args_with(choice_args)?;
    match other {
        Some((value, label, context)) => {
            if !matches!(variant.fields, Fields::Unit) {
                return Err(Error::new(
                    variant.fields.span(),
                    "a choice is a variant without fields",
                ));
            }
            Ok(Variant::Choice {
                label: label.unwrap_or_else(|| spaced(&ident.to_string())),
                ident,
                value,
                context,
            })
        }
        None => {
            let holds_a_string = match &variant.fields {
                Fields::Unnamed(fields) if fields.unnamed.len() == 1 => {
                    let ty = &fields.unnamed[0].ty;
                    quote!(#ty).to_string() == "String"
                }
                _ => false,
            };
            if !holds_a_string {
                return Err(Error::new(
                    variant.span(),
                    "the variant that keeps the other values holds them: `Other(String)`",
                ));
            }
            Ok(Variant::Other(ident))
        }
    }
}

/// What `#[choice("value", "Label", ctx = "..")]` says: its value, its
/// label, its label's context.
type Said = (LitStr, Option<String>, Option<LitStr>);

/// `#[choice("value", "Label", ctx = "..")]`'s value, label and context,
/// or `None` for `#[choice(other)]`.
fn choice_args(input: syn::parse::ParseStream) -> Result<Option<Said>> {
    if input.peek(syn::Ident) {
        let word: syn::Ident = input.parse()?;
        if word != "other" {
            return Err(Error::new(
                word.span(),
                "expected a value, #[choice(\"value\", \"Label\")], or `other`",
            ));
        }
        return Ok(None);
    }
    let value: LitStr = input.parse()?;
    let label = match input.parse::<Option<Token![,]>>()? {
        Some(_) if input.peek(LitStr) => Some(input.parse::<LitStr>()?.value()),
        _ => None,
    };
    let context = match label.is_some() && input.parse::<Option<Token![,]>>()?.is_some() {
        true if !input.is_empty() => Some(context(input)?),
        _ => None,
    };
    Ok(Some((value, label, context)))
}

/// `ctx = ".."`, after a choice's label.
fn context(input: syn::parse::ParseStream) -> Result<LitStr> {
    let word: syn::Ident = input.parse()?;
    if word != "ctx" {
        return Err(Error::new(
            word.span(),
            "after a choice's label, `ctx = \"…\"`: the label's context in the crate's catalogue",
        ));
    }
    input.parse::<Token![=]>()?;
    input.parse()
}
