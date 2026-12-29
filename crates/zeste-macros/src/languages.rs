//! `#[derive(Languages)]`: the application's enum of languages, checked
//! against `[workspace.metadata.zeste] languages` (its variants the list's
//! codes, `PtBr` for `pt_br`, in its order), made a `zeste::i18n::Language`
//! (and a `HasLanguage`, for `tr!`), read and written as its codes.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::spanned::Spanned;
use syn::{DeriveInput, Error, Result};

use crate::metadata;

/// The derive.
pub fn expand(input: DeriveInput) -> Result<TokenStream> {
    let syn::Data::Enum(data) = &input.data else {
        return Err(Error::new(
            input.span(),
            "`Languages` is derived on an enum: `enum Lang { Fr, En }`",
        ));
    };
    let (codes, manifest) =
        metadata::languages().map_err(|why| Error::new(input.ident.span(), why))?;
    let written: Vec<String> = data.variants.iter().map(|v| v.ident.to_string()).collect();
    let expected: Vec<String> = codes.iter().map(|c| metadata::variant(c)).collect();
    if let Some(variant) = data.variants.iter().find(|v| !v.fields.is_empty()) {
        return Err(Error::new(
            variant.span(),
            "a language is a variant without fields",
        ));
    }
    if written != expected {
        return Err(Error::new(
            input.ident.span(),
            format!(
                "`{}` says the languages {}, and the workspace's Cargo.toml `{}`: its variants are \
                 the list's codes, in its order, the master first (`languages = [{}]`)",
                input.ident,
                written.join(", "),
                expected.join(", "),
                codes
                    .iter()
                    .map(|c| format!("\"{c}\""))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ));
    }
    Ok(emit(&input.ident, &codes, &metadata::tracked(&manifest)))
}

/// `Language`, `Display`, `FromStr`, serde as the codes.
fn emit(name: &syn::Ident, codes: &[String], tracked: &TokenStream) -> TokenStream {
    let (q, serde) = (quote!(::zeste::query), quote!(::zeste::__private::serde));
    let variants: Vec<syn::Ident> = codes
        .iter()
        .map(|c| format_ident!("{}", metadata::variant(c)))
        .collect();
    let indexes = 0..variants.len();
    let unknown = format!("not a language of the application ({})", codes.join(", "));
    quote! {
        #tracked

        impl #q::i18n::Language for #name {
            const ALL: &'static [Self] = &[#(#name::#variants),*];
            const CODES: &'static [&'static str] = &[#(#codes),*];
            fn index(self) -> usize {
                match self { #(#name::#variants => #indexes),* }
            }
        }

        impl #q::translate::HasLanguage for #name {
            fn language_index(&self) -> usize {
                #q::i18n::Language::index(*self)
            }

            fn language_code(&self) -> &'static str {
                #q::i18n::Language::code(*self)
            }
        }

        impl ::core::fmt::Display for #name {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                f.write_str(#q::i18n::Language::code(*self))
            }
        }

        impl ::core::str::FromStr for #name {
            type Err = ::std::string::String;
            fn from_str(code: &str) -> ::core::result::Result<Self, Self::Err> {
                <Self as #q::i18n::Language>::parse(code)
                    .ok_or_else(|| ::std::format!("`{code}`: {}", #unknown))
            }
        }

        impl #serde::Serialize for #name {
            fn serialize<S: #serde::Serializer>(&self, s: S) -> ::core::result::Result<S::Ok, S::Error> {
                s.serialize_str(#q::i18n::Language::code(*self))
            }
        }

        impl<'de> #serde::Deserialize<'de> for #name {
            fn deserialize<D: #serde::Deserializer<'de>>(d: D) -> ::core::result::Result<Self, D::Error> {
                let code = <::std::string::String as #serde::Deserialize>::deserialize(d)?;
                code.parse().map_err(<D::Error as #serde::de::Error>::custom)
            }
        }
    }
}
