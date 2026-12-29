//! `#[derive(ParamValue)]`: an enum of unit variants as the values one
//! query parameter takes (`?show=all`), each variant's value its name in
//! snake_case or its `#[value(name = "…")]`.

use proc_macro2::TokenStream;
use quote::quote;
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Error, Fields, Ident, LitStr, Result};

/// `#[derive(ParamValue)]`: `impl ParamType`, read from one of the values,
/// described as an enum of them.
pub fn expand_value(input: DeriveInput) -> Result<TokenStream> {
    let Data::Enum(data) = &input.data else {
        return Err(Error::new(
            input.span(),
            "ParamValue can only be derived on an enum of unit variants",
        ));
    };
    let mut arms = Vec::new();
    let mut values = Vec::new();
    for variant in &data.variants {
        let value = value(variant)?;
        let ident = &variant.ident;
        arms.push(quote!(#value => ::core::result::Result::Ok(Self::#ident),));
        values.push(value);
    }
    let name = &input.ident;
    let values_text = values
        .iter()
        .map(|v| v.value())
        .collect::<Vec<_>>()
        .join(", ");
    Ok(quote! {
        impl ::zeste::api::ParamType for #name {
            fn parse(raw: &str) -> ::core::result::Result<Self, ::zeste::api::Message> {
                match raw.trim() {
                    #(#arms)*
                    _ => {
                        let values = ::std::string::String::from(#values_text);
                        ::core::result::Result::Err(::zeste::api::Msg::OneOf { values }.into())
                    }
                }
            }

            fn schema() -> ::zeste::__private::serde_json::Value {
                ::zeste::api::parameters::enum_schema(&[#(#values),*])
            }
        }
    })
}

/// A unit variant's value.
fn value(variant: &syn::Variant) -> Result<LitStr> {
    if !matches!(variant.fields, Fields::Unit) {
        return Err(Error::new(
            variant.span(),
            "a value of a parameter is a unit variant",
        ));
    }
    let mut value = LitStr::new(&snake(&variant.ident), variant.ident.span());
    for attr in variant.attrs.iter().filter(|a| a.path().is_ident("value")) {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("name") {
                value = meta.value()?.parse()?;
                Ok(())
            } else {
                Err(meta.error("unknown key: expected `name`"))
            }
        })?;
    }
    Ok(value)
}

/// `ShowAll` → `show_all`.
fn snake(ident: &Ident) -> String {
    let mut out = String::new();
    for (i, c) in ident.unraw().to_string().chars().enumerate() {
        if c.is_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}
