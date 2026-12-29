//! `FIELDS`: a `FieldDef` per field, what the field set reads to resolve
//! a request's `fields` and `include` (sent by default or on request,
//! implied fields, who may read it, a nested serializer's fields and
//! filters) and what the cache reads (the tables an annotation or a
//! computed value reads).

use proc_macro2::TokenStream;
use quote::quote;

use super::{api, nested};
use crate::serializer::{Allow, Field, Kind, SerializerDef};

/// The `FIELDS` entries, in the fields' order.
pub(super) fn defs(serializer: &SerializerDef) -> Vec<TokenStream> {
    serializer.fields.iter().map(def).collect()
}

/// One field's `FieldDef`.
fn def(field: &Field) -> TokenStream {
    let (api, json, selection) = (api(), field.json(), &field.selection);
    let mandatory = selection.mandatory.then(|| quote!(.mandatory()));
    let on_request = selection.on_request.then(|| quote!(.on_request()));
    let default_with = (selection.default_with.as_ref()).map(|param| quote!(.default_with(#param)));
    let implies = (!selection.implies.is_empty()).then(|| {
        let implied = &selection.implies;
        quote!(.implies(&[#(#implied),*]))
    });
    let readable = selection.readable.as_ref().map(|readable| {
        let rule = readable.tokens(&api);
        quote!(.readable(#rule))
    });
    let nested = nested_def(field);
    let reads = reads(field).map(|f| quote!(.reads(#f)));
    quote!(#api::FieldDef::new(#json) #mandatory #on_request #default_with #implies #readable #nested #reads)
}

/// A nested field's `NestedDef`: the child's fields and aliases, the
/// selection inside, what a request may add, the filters of a list.
fn nested_def(field: &Field) -> Option<TokenStream> {
    let (Kind::Nested { fields, allow, .. }, Some((child, _))) = (&field.kind, field.child())
    else {
        return None;
    };
    let api = api();
    let child_model = quote!(<#child as #api::Serializer>::Model);
    let selection = fields
        .as_ref()
        .map(|names| quote!(.selection(&[#(#names),*])));
    let allow = match allow {
        None => None,
        Some(Allow::All) => Some(quote!(.allow_all())),
        Some(Allow::Names(names)) => Some(quote!(.allow(&[#(#names),*]))),
    };
    let filters = nested::filter_names(field).map(|(ty, names)| {
        quote! {
            .filters(#api::NestedFilters {
                names: || #names,
                check: #api::nested::check_filters::<#child_model, #ty>,
            })
        }
    });
    Some(quote! {
        .nested(#api::NestedDef::new(|| <#child as #api::Serializer>::FIELDS)
            .aliases(|| <#child as #api::Serializer>::ALIASES)
            #selection #allow #filters)
    })
}

/// What an annotation or a computed value reads besides the model, as a
/// function: an annotation's relations, told from its expression when it
/// does not depend on the request; what `reads(..)` says; unknown
/// otherwise (a cache keeps no answer of it).
fn reads(field: &Field) -> Option<TokenStream> {
    let api = api();
    let declared = match &field.kind {
        // The levels read the grants, the model's and its parents'.
        Kind::Computed {
            levels: Some(model),
            ..
        } => Some(quote!(<#model as ::zeste::query::HasGrants>::grants_tables())),
        _ => field
            .reads
            .as_ref()
            .map(|models| quote!(::std::vec![#(<#models as ::zeste::query::Model>::TABLE),*])),
    };
    match (&field.kind, &declared) {
        (Kind::Annotated { expr, .. }, _) if !uses_ctx(expr) => {
            let more = declared
                .clone()
                .unwrap_or_else(|| quote!(::std::vec::Vec::<&'static str>::new()));
            Some(quote! {{
                fn reads() -> ::core::option::Option<::std::vec::Vec<&'static str>> {
                    let mut tables = match #api::nested::AnnotationExpr::annotation_expr(#expr) {
                        ::core::option::Option::Some(expr) => {
                            ::zeste::query::tables_read(&expr)?
                        }
                        ::core::option::Option::None => ::std::vec::Vec::new(),
                    };
                    let more: ::std::vec::Vec<&'static str> = #more;
                    tables.extend(more);
                    ::core::option::Option::Some(tables)
                }
                reads
            }})
        }
        (Kind::Annotated { .. } | Kind::Computed { .. }, Some(declared)) => Some(quote! {{
            fn reads() -> ::core::option::Option<::std::vec::Vec<&'static str>> {
                ::core::option::Option::Some(#declared)
            }
            reads
        }}),
        (Kind::Annotated { .. } | Kind::Computed { .. }, None) => Some(quote! {{
            fn reads() -> ::core::option::Option<::std::vec::Vec<&'static str>> {
                ::core::option::Option::None
            }
            reads
        }}),
        _ => None,
    }
}

/// Does the expression name `ctx` (the request), so that it cannot be
/// built without one?
fn uses_ctx(expr: &syn::Expr) -> bool {
    fn walk(tokens: TokenStream) -> bool {
        tokens.into_iter().any(|token| match token {
            proc_macro2::TokenTree::Ident(ident) => ident == "ctx",
            proc_macro2::TokenTree::Group(group) => walk(group.stream()),
            _ => false,
        })
    }
    walk(quote!(#expr))
}
