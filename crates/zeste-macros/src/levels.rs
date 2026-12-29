//! `#[derive(Levels)]`: permission levels, each bringing others. The enum
//! is an enum of choices as `TextChoices` writes it (a variant without
//! `#[choice(..)]` stored as its name in capitals, `"WRITE"`), plus
//! `impl Levels`: what each level brings, closed here, when the code
//! compiles (`closure.rs`).
//!
//! `#[levels(chain)]`: each level brings the ones after it (the first is
//! the highest). `#[levels(implies(Admin => [Write], Write => [Region,
//! Storage], Region => [Read], Storage => [Read]))]`: each arrow, "brings".

mod closure;

use proc_macro2::TokenStream;
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::spanned::Spanned;
use syn::{DeriveInput, Error, Ident, Result, Token, bracketed};

use crate::choices::{ChoicesDef, Unsaid};

/// The derive: the choices, then the levels.
pub fn expand(input: DeriveInput) -> Result<TokenStream> {
    let def = ChoicesDef::parse(&input, Unsaid::Capitals)?;
    def.check()?;
    if let Some(other) = def.others().next() {
        return Err(Error::new(
            other.span(),
            "a level is one of the enum's: `#[choice(other)]` has no place among levels",
        ));
    }
    let variants: Vec<Ident> = match &input.data {
        syn::Data::Enum(data) => data.variants.iter().map(|v| v.ident.clone()).collect(),
        _ => unreachable!("ChoicesDef::parse refused it"),
    };
    if variants.len() > 64 {
        return Err(Error::new(input.span(), "64 levels at most"));
    }
    let arrows = arrows(&input, &variants)?;
    let brings = closure::close(&input.ident, &variants, &arrows)?;
    let choices = def.emit();
    let levels = emit(&input.ident, &variants, &brings);
    Ok(quote!(#choices #levels))
}

/// How the levels imply each other.
enum Implies {
    /// Each brings the ones after it.
    Chain,
    /// Each arrow: a level, what it brings.
    Arrows(Vec<(Ident, Vec<Ident>)>),
}

impl Parse for Implies {
    fn parse(input: ParseStream) -> Result<Self> {
        let word: Ident = input.parse()?;
        match word.to_string().as_str() {
            "chain" => Ok(Implies::Chain),
            "implies" => {
                let content;
                syn::parenthesized!(content in input);
                let mut arrows = Vec::new();
                while !content.is_empty() {
                    let from: Ident = content.parse()?;
                    content.parse::<Token![=>]>()?;
                    let list;
                    bracketed!(list in content);
                    let to = list.parse_terminated(Ident::parse, Token![,])?;
                    arrows.push((from, to.into_iter().collect()));
                    if !content.is_empty() {
                        content.parse::<Token![,]>()?;
                    }
                }
                Ok(Implies::Arrows(arrows))
            }
            _ => Err(Error::new(
                word.span(),
                "expected `chain` or `implies(Level => [Other, ..], ..)`",
            )),
        }
    }
}

/// The arrows `#[levels(..)]` says, by position: `chain`'s or those
/// written.
fn arrows(input: &DeriveInput, variants: &[Ident]) -> Result<Vec<(usize, Ident, usize)>> {
    let Some(attr) = input.attrs.iter().find(|a| a.path().is_ident("levels")) else {
        return Err(Error::new(
            input.ident.span(),
            "levels say what each brings: #[levels(chain)] (each brings the ones after it) or \
             #[levels(implies(Admin => [Write], ..))]",
        ));
    };
    let position = |ident: &Ident| {
        variants.iter().position(|v| v == ident).ok_or_else(|| {
            Error::new(
                ident.span(),
                format!("`{ident}` is not a level of `{}`", input.ident),
            )
        })
    };
    Ok(match attr.parse_args::<Implies>()? {
        Implies::Chain => (1..variants.len())
            .map(|i| (i - 1, variants[i].clone(), i))
            .collect(),
        Implies::Arrows(written) => {
            let mut out = Vec::new();
            for (from, to) in written {
                let from = position(&from)?;
                for to in to {
                    out.push((from, to.clone(), position(&to)?));
                }
            }
            out
        }
    })
}

/// `impl Levels`: every level, what each brings, its position; and
/// `Default`, the last level, what a model read in part holds.
fn emit(name: &Ident, variants: &[Ident], brings: &[u64]) -> TokenStream {
    let q = quote!(::zeste::query);
    let arms = variants
        .iter()
        .enumerate()
        .map(|(i, v)| quote!(#name::#v => #i,));
    let last = variants.last();
    quote! {
        impl ::core::default::Default for #name {
            fn default() -> Self {
                #name::#last
            }
        }

        impl #q::Levels for #name {
            const ALL: &'static [Self] = &[#(#name::#variants),*];
            const BRINGS: &'static [u64] = &[#(#brings),*];

            fn position(self) -> usize {
                match self {
                    #(#arms)*
                }
            }
        }
    }
}
