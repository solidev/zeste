//! The two items a filterset's derive writes: `impl FilterSet` (its
//! names, the reading of each filter from the query string, the filtering
//! of the query, the OpenAPI parameters) and `impl Parameters`, so that a
//! resource may also list it as typed parameters, for the filters its
//! mode applies inside a subquery.

use proc_macro2::TokenStream;
use quote::quote;

use super::{Filter, FilterSetDef, Target};
use crate::util::{inner, is};

/// `impl FilterSet` and `impl Parameters`.
pub(super) fn all(def: &FilterSetDef) -> TokenStream {
    let (name, model) = (&def.ident, &def.model);
    let refused = &def.refused;
    let all_names = def.filters.iter().flat_map(|f| &f.names).chain(refused);
    let all_names = quote!(#(#all_names),*);
    let parse = def.filters.iter().map(|filter| {
        let (ident, read) = (&filter.ident, read(filter));
        quote!(#ident: #read)
    });
    let apply = def.filters.iter().map(apply);
    let parameters = def
        .filters
        .iter()
        .flat_map(parameters)
        .chain(refused.iter().map(refused_parameter));
    quote! {
        impl ::zeste::api::FilterSet<#model> for #name {
            const NAMES: &'static [&'static str] = &[#all_names];

            fn parse(parser: &mut ::zeste::api::Parser<'_>) -> Self {
                parser.refuse(&[#(#refused),*]);
                #name { #(#parse),* }
            }

            #[allow(unused_variables)]
            fn apply(
                self,
                mut query: ::zeste::query::Query<#model>,
                params: &::zeste::api::QueryParams,
                ctx: &::zeste::api::Ctx,
            ) -> ::zeste::query::Query<#model> {
                let filters = &self;
                #(#apply)*
                query
            }

            fn parameters() -> ::std::vec::Vec<::zeste::api::openapi::Parameter> {
                ::std::vec![#(#parameters),*]
            }

            fn own_parameters(set: &mut ::zeste::api::ParameterSet) {
                set.filters::<Self>();
            }
        }

        // A filterset is typed parameters too: a resource may list one of
        // another model (`parameters(RelationFilters)`), for the filters
        // its mode applies inside a subquery (`ctx.parameters::<…>()`).
        impl ::zeste::api::Parameters for #name {
            const NAMES: &'static [&'static str] = &[#all_names];
            const ON: &'static [&'static str] = &["list", "retrieve"];

            fn read(parser: &mut ::zeste::api::Parser<'_>) -> Self {
                <Self as ::zeste::api::FilterSet<#model>>::parse(parser)
            }

            fn describe() -> ::std::vec::Vec<::zeste::api::openapi::Parameter> {
                <Self as ::zeste::api::FilterSet<#model>>::parameters()
            }
        }
    }
}

/// A filter's value read from the query string, by its names: how follows
/// its type (a key, text, a flag, a list, what parses from text); a plain
/// filter on a key whose model has a prefix reads the key with it.
fn read(filter: &Filter) -> TokenStream {
    let (value, names) = (&filter.value, &filter.names);
    let names = quote!(&[#(#names),*]);
    let list = inner(value, "Vec");
    let read = match list {
        Some(item) if crate::util::names_a_key(item) => quote!(parser.param::<#value>(#names)),
        None if crate::util::names_a_key(value) => quote!(parser.param::<#value>(#names)),
        Some(item) if is(item, "String") => quote!(parser.texts(#names)),
        Some(item) => {
            let message = crate::util::text_messages(item).1;
            quote!(parser.parsed_list(#names, #message))
        }
        None if is(value, "String") => quote!(parser.text(#names)),
        None if is(value, "bool") => quote!(parser.boolean(#names)),
        None => {
            let message = crate::util::text_messages(value).0;
            quote!(parser.parsed(#names, #message))
        }
    };
    let Target::Compare {
        path, plain: true, ..
    } = &filter.target
    else {
        return read;
    };
    if is(value, "bool") {
        return read;
    }
    let (keyed, message) = match list {
        Some(item) if crate::util::names_a_key(item) => (
            quote!(key_list),
            quote!(::zeste::api::parameters::key_messages::<#item>().1),
        ),
        None if crate::util::names_a_key(value) => (
            quote!(key),
            quote!(::zeste::api::parameters::key_messages::<#value>().0),
        ),
        Some(item) => {
            let message = crate::util::text_messages(item).1;
            (quote!(key_list), quote!(#message))
        }
        None => {
            let message = crate::util::text_messages(value).0;
            (quote!(key), quote!(#message))
        }
    };
    quote! {
        match (#path).prefix() {
            ::core::option::Option::Some(prefix) => parser.#keyed(#names, #message, prefix),
            ::core::option::Option::None => #read,
        }
    }
}

/// A filter applied to the query when its value was sent.
fn apply(filter: &Filter) -> TokenStream {
    let ident = &filter.ident;
    let condition = match &filter.target {
        Target::Tree {
            path,
            model,
            walk,
            options,
        } => quote!(query = query.filter(#path.in_sub(#model::#walk(value) #(#options)*));),
        Target::Compare { path, call, .. } => quote!(query = query.filter(#path.#call(value));),
        Target::Method {
            method,
            filters,
            ctx,
        } => {
            // What a method is given after the query and the value: the
            // filterset, then the request.
            let params_arg = filters.then(|| quote!(, filters));
            let ctx_arg = ctx.then(|| quote!(, ctx));
            let extra = quote!(#params_arg #ctx_arg);
            // Lists and strings are lent, the rest is passed by value.
            if inner(&filter.value, "Vec").is_some() || is(&filter.value, "String") {
                quote!(query = #method(query, &value #extra);)
            } else {
                quote!(query = #method(query, value #extra);)
            }
        }
    };
    quote! {
        if let ::core::option::Option::Some(value) = ::core::clone::Clone::clone(&filters.#ident) {
            #condition
        }
    }
}

/// A filter's OpenAPI parameters, one per name: its schema (a list is
/// comma-separated text), its description, then the derive's note (an
/// alias says whose it is).
fn parameters(filter: &Filter) -> Vec<TokenStream> {
    let (value, names) = (&filter.value, &filter.names);
    let json = quote!(::zeste::__private::serde_json::json);
    let (schema, note) = match inner(value, "Vec") {
        Some(item) => {
            let item = crate::util::text_schema(item);
            (
                quote!(::zeste::api::openapi::listed(&#item)),
                "Comma-separated.",
            )
        }
        None if is(value, "String") => (quote!(#json!({ "type": "string" })), ""),
        None if is(value, "bool") => (quote!(#json!({ "type": "boolean" })), ""),
        None => (crate::util::text_schema(value), ""),
    };
    names
        .iter()
        .enumerate()
        .map(|(at, name)| {
            let note = match at {
                0 => note.to_owned(),
                _ => format!("The same as `{}`. {note}", names[0].value()),
            };
            // Its description first, then the derive's note.
            let note = match filter.description.as_deref().filter(|d| !d.is_empty()) {
                Some(text) => format!("{text}\n\n{note}"),
                None => note,
            };
            let described = (!note.is_empty()).then(|| quote!(.described(#note.trim())));
            quote! {
                ::zeste::api::openapi::Parameter::new(#name, #schema) #described
            }
        })
        .collect()
}

/// A refused parameter in the document: any text, said `deprecated`,
/// its description the error it is answered with.
fn refused_parameter(name: &syn::LitStr) -> TokenStream {
    let json = quote!(::zeste::__private::serde_json::json);
    quote! {
        ::zeste::api::openapi::Parameter::new(#name, #json!({ "type": "string" }))
            .described(&::std::format!(
                "Not supported: sent with a value, it is answered with a 400, `{}`.",
                #json!({ #name: [::zeste::api::params::REFUSED] })
            ))
            .deprecated()
    }
}
