//! What a struct of parameters writes: `impl Parameters` (the names it
//! reads, the operations it is read on, how each field is read from the
//! query string, and its OpenAPI parameters, one per name), then the
//! check that each reader named declares it.

use proc_macro2::TokenStream;
use quote::quote;

use super::{Param, ParametersDef, Read};

impl ParametersDef {
    /// `impl Parameters`, and the check of its readers.
    pub(super) fn emit(&self) -> TokenStream {
        let name = &self.name;
        let all_names = self.params.iter().flat_map(|p| &p.names);
        let on = &self.on;
        let reads = self.params.iter().map(Param::read);
        let describe = self.params.iter().flat_map(Param::describe);
        let checks = self
            .read_by
            .iter()
            .map(|reader| quote!(declared::<#reader>();));
        quote! {
            impl ::zeste::api::Parameters for #name {
                const NAMES: &'static [&'static str] = &[#(#all_names),*];
                const ON: &'static [&'static str] = &[#(#on),*];

                fn read(parser: &mut ::zeste::api::Parser<'_>) -> Self {
                    #name { #(#reads),* }
                }

                fn describe() -> ::std::vec::Vec<::zeste::api::openapi::Parameter> {
                    ::std::vec![#(#describe),*]
                }
            }

            // Every reader named lists the struct: a compile error otherwise.
            const _: () = {
                fn declared<T: ::zeste::api::Declares<#name>>() {}
                #[allow(dead_code)]
                fn readers() {
                    #(#checks)*
                }
            };
        }
    }
}

impl Param {
    /// The field, read from the query string (`ident: parser.param(…)`).
    fn read(&self) -> TokenStream {
        let (ident, names) = (&self.ident, &self.names);
        let read = match &self.read {
            Read::Present => quote!(parser.present(&[#(#names),*])),
            Read::Optional(_) => quote!(parser.param(&[#(#names),*])),
            Read::Default(None) => quote!(parser.param(&[#(#names),*]).unwrap_or_default()),
            Read::Default(Some(value)) => {
                quote!(parser.param(&[#(#names),*]).unwrap_or_else(|| #value))
            }
        };
        quote!(#ident: #read)
    }

    /// Its OpenAPI parameters: one per name, an alias described as the
    /// same as the first.
    fn describe(&self) -> Vec<TokenStream> {
        let names = &self.names;
        let description = self.description.as_deref().filter(|d| !d.is_empty());
        let value_type = match &self.read {
            Read::Present => return self.describe_present(description),
            Read::Optional(value_type) => value_type,
            Read::Default(_) => &self.ty,
        };
        let schema = quote!(<#value_type as ::zeste::api::ParamType>::schema());
        let mut describe = Vec::new();
        for (at, name) in names.iter().enumerate() {
            let text = match (at, description) {
                (0, Some(text)) => text.trim().to_owned(),
                (0, None) => String::new(),
                (_, text) => format!(
                    "The same as `{}`.{}",
                    names[0].value(),
                    text.map(|t| format!(" {}", t.trim())).unwrap_or_default()
                ),
            };
            let described = (!text.is_empty()).then(|| quote!(.described(#text)));
            describe.push(quote! {
                ::zeste::api::openapi::Parameter::new(#name, #schema) #described
            });
        }
        describe
    }

    /// A `present` parameter's: a string of any value.
    fn describe_present(&self, description: Option<&str>) -> Vec<TokenStream> {
        let names = &self.names;
        let text = match description {
            Some(text) => format!("{} Any value, even empty.", text.trim()),
            None => "Any value, even empty.".to_owned(),
        };
        let mut describe = Vec::new();
        for (at, name) in names.iter().enumerate() {
            let text = match at {
                0 => text.clone(),
                _ => format!("The same as `{}`. {text}", names[0].value()),
            };
            describe.push(quote! {
                ::zeste::api::openapi::Parameter::new(
                    #name,
                    ::zeste::__private::serde_json::json!({ "type": "string" }),
                )
                .described(#text)
            });
        }
        describe
    }
}
