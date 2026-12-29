//! `#[derive(HasLanguage)]`: a struct that holds what says its language
//! (a template's, with its page or its language), so that `tr!(self, ..)`
//! takes it. The field is the one marked `#[language]`, else the one
//! named `lang`, else `page`.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{DeriveInput, Error, Result};

const SHAPE: &str = "`HasLanguage` is derived on a struct with a field that says the language: \
                     named `lang` or `page`, or marked `#[language]`";

/// The derive.
pub fn derive(input: DeriveInput) -> Result<TokenStream> {
    let syn::Data::Struct(data) = &input.data else {
        return Err(Error::new(input.ident.span(), SHAPE));
    };
    let fields: Vec<(usize, &syn::Field)> = data.fields.iter().enumerate().collect();
    let marked = fields
        .iter()
        .find(|(_, f)| f.attrs.iter().any(|a| a.path().is_ident("language")));
    let named = |name: &str| {
        fields
            .iter()
            .find(|(_, f)| f.ident.as_ref().is_some_and(|i| i == name))
    };
    let (at, field) = marked
        .or_else(|| named("lang"))
        .or_else(|| named("page"))
        .ok_or_else(|| Error::new(input.ident.span(), SHAPE))?;
    let member = match &field.ident {
        Some(ident) => quote!(#ident),
        None => {
            let at = syn::Index::from(*at);
            quote!(#at)
        }
    };
    let name = &input.ident;
    let (generics, types, bounds) = input.generics.split_for_impl();
    let trait_ = quote!(::zeste::query::translate::HasLanguage);
    Ok(quote! {
        impl #generics #trait_ for #name #types #bounds {
            fn language_index(&self) -> usize {
                #trait_::language_index(&self.#member)
            }

            fn language_code(&self) -> &'static str {
                #trait_::language_code(&self.#member)
            }

            fn translations(
                &self,
            ) -> ::core::option::Option<&'static ::zeste::query::translate::library::Libraries> {
                #trait_::translations(&self.#member)
            }
        }
    })
}
