//! The `impl JsonSchema` of the type, from its two sides: `schema` (as
//! sent, a component of its own when the type is named), `read_schema`
//! (as read: the same component when serde reads what it sends,
//! `<Name>Request` otherwise), `schema_name` (with its type arguments'
//! names), `check` (`checks.rs`); and `impl ObjectSchema` when the type is always sent as an
//! object, which is what lets another type flatten it.

use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::ext::IdentExt as _;
use syn::{DeriveInput, Generics, Type};

use super::Built;

/// The type's `impl JsonSchema`, and its `impl ObjectSchema` when it has
/// one.
pub(super) fn all(
    input: &DeriveInput,
    sent: &Built,
    read: &Built,
    check: &TokenStream,
) -> TokenStream {
    let api = quote!(::zeste::api);
    let json_ = quote!(::zeste::__private::serde_json);
    let name = &input.ident;
    let params: Vec<syn::Ident> = input
        .generics
        .type_params()
        .map(|p| p.ident.clone())
        .collect();
    let generics = bounds(&input.generics, &params, sent, read);
    let (object_checks, read_checks) = object_checks(sent, read);
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
    let schema_name = schema_name(input, &params);
    let (schema, read_schema) = bodies(sent, read);
    let object_impl = sent.is_object.then(|| {
        quote! {
            impl #impl_generics #api::openapi::ObjectSchema for #name #ty_generics #where_clause {}
        }
    });
    quote! {
        impl #impl_generics #api::openapi::JsonSchema for #name #ty_generics #where_clause {
            #[allow(unused_variables, unused_mut)]
            fn schema(components: &mut #api::openapi::Components) -> #json_::Value {
                // What is flattened is sent as an object: said at its field.
                fn __object<T: ?::core::marker::Sized + #api::openapi::ObjectSchema>() {}
                #(#object_checks)*
                #schema
            }

            #[allow(unused_variables, unused_mut)]
            fn read_schema(components: &mut #api::openapi::Components) -> #json_::Value {
                #[allow(dead_code)]
                fn __object<T: ?::core::marker::Sized + #api::openapi::ObjectSchema>() {}
                #(#read_checks)*
                #read_schema
            }

            #check

            fn schema_name() -> ::std::string::String {
                #schema_name
            }
        }

        #object_impl
    }
}

/// The bounds: each type parameter has a schema; what is flattened is an
/// object.
fn bounds(generics: &Generics, params: &[syn::Ident], sent: &Built, read: &Built) -> Generics {
    let api = quote!(::zeste::api);
    let mut generics = generics.clone();
    let mut objects = sent.objects.clone();
    objects.extend(read.objects.iter().cloned());
    let clause = generics.make_where_clause();
    for p in params {
        clause
            .predicates
            .push(syn::parse_quote!(#p: #api::openapi::JsonSchema));
    }
    // A type of the parameters must be an object for every instance; any
    // other is checked at its field (`object_checks`).
    let mut seen: Vec<String> = Vec::new();
    for (ty, span) in objects.iter().filter(|(ty, _)| mentions(ty, params)) {
        let key = quote!(#ty).to_string();
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        clause
            .predicates
            .push(syn::parse_quote_spanned!(*span=> #ty: #api::openapi::ObjectSchema));
    }
    generics
}

/// Does `ty` name one of the type parameters `params`?
fn mentions(ty: &Type, params: &[syn::Ident]) -> bool {
    fn walk(tokens: TokenStream, params: &[syn::Ident]) -> bool {
        tokens.into_iter().any(|token| match token {
            proc_macro2::TokenTree::Ident(ident) => params.contains(&ident),
            proc_macro2::TokenTree::Group(group) => walk(group.stream(), params),
            _ => false,
        })
    }
    walk(quote!(#ty), params)
}

/// The calls that check a flattened type is an object, in `schema` and in
/// `read_schema`: each once, at its field, on the side that sends it.
fn object_checks(sent: &Built, read: &Built) -> (Vec<TokenStream>, Vec<TokenStream>) {
    let check = |(ty, span): &(Type, Span)| quote_spanned!(*span=> __object::<#ty>(););
    let told: Vec<String> = sent
        .objects
        .iter()
        .map(|(ty, _)| quote!(#ty).to_string())
        .collect();
    let read_checks = read
        .objects
        .iter()
        .filter(|(ty, _)| !told.contains(&quote!(#ty).to_string()))
        .map(check)
        .collect();
    (sent.objects.iter().map(check).collect(), read_checks)
}

/// The schema's name: the type's, with its type arguments' when generic
/// (`Page_for_Station`).
fn schema_name(input: &DeriveInput, params: &[syn::Ident]) -> TokenStream {
    let api = quote!(::zeste::api);
    let own_name = input.ident.unraw().to_string();
    match params.is_empty() {
        true => quote!(::std::string::String::from(#own_name)),
        false => quote! {{
            let arguments: ::std::vec::Vec<::std::string::String> =
                ::std::vec![#(<#params as #api::openapi::JsonSchema>::schema_name()),*];
            ::std::format!("{}_for_{}", #own_name, arguments.join("_and_"))
        }},
    }
}

/// The bodies of `schema` and `read_schema`: a named type's are its
/// component (as read, the same one when serde reads what it sends,
/// `<Name>Request` otherwise); another's are its schema inline.
fn bodies(sent: &Built, read: &Built) -> (TokenStream, TokenStream) {
    let api = quote!(::zeste::api);
    let sent_body = &sent.body;
    let read_body = &read.body;
    let schema = match sent.named {
        true => quote! {
            let name = <Self as #api::openapi::JsonSchema>::schema_name();
            components.named_type::<Self>(&name, |components| #sent_body)
        },
        false => quote!(#sent_body),
    };
    let read_schema = match read.named {
        true => quote! {
            let name = <Self as #api::openapi::JsonSchema>::schema_name();
            #api::openapi::derive::read_named::<Self>(
                components,
                &name,
                |components| #sent_body,
                |components| #read_body,
            )
        },
        false => quote!(#read_body),
    };
    (schema, read_schema)
}
