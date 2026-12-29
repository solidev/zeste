//! `impl Serializer`, what the API serves a resource's output with: its
//! fields (`defs.rs`), aliases (`aliases.rs`) and groups (`checks.rs`); the
//! columns a selection reads and a row's output (`build.rs`); its schema
//! (`schema.rs`); what is loaded for a page (`loaded.rs`); here, the tables
//! it reads (a cache's key) and the parameters it declares, with its
//! nested serializers'. And `impl Declares`, for each parameter type it
//! reads, which `ctx.parameters::<P>()` asks of the output.

use proc_macro2::TokenStream;
use quote::quote;

use super::{aliases, api, build, checks, defs, loaded, loaded_name, schema};
use crate::serializer::SerializerDef;

/// `impl Serializer`.
pub(super) fn serializer(serializer: &SerializerDef) -> TokenStream {
    let (api, name, model) = (api(), &serializer.ident, &serializer.model);
    let loaded_name = loaded_name(serializer);
    let (defs, alias_defs) = (defs::defs(serializer), aliases::aliases(serializer));
    let group_slugs = checks::groups(serializer);
    let columns = build::columns(serializer);
    let children: Vec<&syn::Type> = (serializer.fields.iter())
        .filter_map(|field| field.child().map(|(child, _)| child))
        .collect();
    let listed = &serializer.args.parameters;
    let schema = schema::schema(serializer);
    let (load, build) = (loaded::load(serializer), build::build(serializer));
    quote! {
        impl #api::Serializer for #name {
            type Model = #model;
            type Loaded = #loaded_name;

            const FIELDS: &'static [#api::FieldDef] = &[#(#defs),*];
            const ALIASES: &'static [#api::Alias] = &[#(#alias_defs),*];
            const GROUPS: &'static [&'static str] = &[#(#group_slugs),*];

            #columns

            fn tables() -> ::std::vec::Vec<&'static str> {
                #[allow(unused_mut)]
                let mut tables = ::std::vec![<#model as ::zeste::query::Model>::TABLE];
                #(tables.extend(<#children as #api::Serializer>::tables());)*
                tables
            }

            #[allow(unused_variables)]
            fn parameters(set: &mut #api::ParameterSet) {
                #(set.add::<#listed>();)*
                #(set.serializer::<#children>();)*
            }

            #schema
            #load
            #build
        }
    }
}

/// `impl Declares<P>` for each type of `parameters(..)`.
pub(super) fn declares(serializer: &SerializerDef) -> TokenStream {
    let (api, name) = (api(), &serializer.ident);
    let listed = &serializer.args.parameters;
    quote!(#(impl #api::Declares<#listed> for #name {})*)
}
