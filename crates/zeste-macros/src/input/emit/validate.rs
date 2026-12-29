//! What the API checks against the database once a body is read, before
//! it writes: each key sent points to a row (`foreign_keys`), a key sent
//! with its model's prefix is read without it (`prefixed`), and no other
//! row has the values of a `unique(..)` set (`unique_sets`); each refusal
//! is an error on its field, as a body's are.

use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::ext::IdentExt;

use crate::input::{InputDef, InputField};

/// `foreign_keys`: each field that points to rows of another table, its
/// table, key and key type.
pub(super) fn foreign_keys(def: &InputDef) -> TokenStream {
    let foreign_keys = def
        .fields
        .iter()
        .flat_map(|field| [m2m_key(field), foreign_key(def, field)])
        .flatten();
    quote! {
        fn foreign_keys() -> ::std::vec::Vec<::zeste::api::input::ForeignKey> {
            ::std::vec![#(#foreign_keys),*]
        }
    }
}

/// `m2m = HOP`: the keys of the hop's targets, each must exist.
fn m2m_key(field: &InputField) -> Option<TokenStream> {
    let (hop, json) = (field.m2m.as_ref()?, &field.json);
    Some(quote! {
        ::zeste::api::input::ForeignKey {
            field: #json,
            table: #hop.to_table,
            pk: #hop.to_col,
            sql_type: #hop.to_sql_type(),
            many: true,
        }
    })
}

/// `fk = Model`: that model's key; `fk`: the one the model's column points
/// to, read when the code compiles (an error there when it is no key).
fn foreign_key(def: &InputDef, field: &InputField) -> Option<TokenStream> {
    let (json, model) = (&field.json, &def.model);
    match field.fk.as_ref()? {
        Some(target) => Some(quote! {
            ::zeste::api::input::ForeignKey {
                field: #json,
                table: <#target as ::zeste::query::Model>::TABLE,
                pk: <#target as ::zeste::query::Model>::PK,
                many: false,
                sql_type: ::zeste::query::meta::sql_type_of(
                    <#target as ::zeste::query::Schema>::COLUMN_DEFS,
                    <#target as ::zeste::query::Model>::PK,
                ),
            }
        }),
        None => {
            // Interpolated, not written out: these paths keep the call
            // site's span, the rest is told at the field.
            let api = quote!(::zeste::api);
            let column_name = field.column.unraw().to_string();
            let not_a_key = format!(
                "`#[input(fk)]` on `{json}`: the column `{column_name}` of the input's model \
                 is not a key (`#[fk(..)]`); say the model it points to, `fk = Model`"
            );
            Some(quote_spanned! {field.ident.span()=> {
                const TARGET: ::zeste::query::Reference = match ::zeste::query::meta::reference_of(
                    <#model as ::zeste::query::Schema>::COLUMN_DEFS,
                    #column_name,
                ) {
                    ::core::option::Option::Some(reference) => reference,
                    ::core::option::Option::None => ::core::panic!(#not_a_key),
                };
                #api::input::ForeignKey {
                    field: #json,
                    table: TARGET.table,
                    pk: TARGET.column,
                    many: false,
                    // The key's column has the type of the key it points to.
                    sql_type: ::zeste::query::meta::sql_type_of(
                        <#model as ::zeste::query::Schema>::COLUMN_DEFS,
                        #column_name,
                    ),
                }
            }})
        }
    }
}

/// `prefixed`: the written fields of a key whose model has a prefix, read
/// without it; the prefix, and whether the key is an integer.
pub(super) fn prefixed(def: &InputDef) -> TokenStream {
    let model = &def.model;
    let prefixed = def.written().map(|field| {
        let (json, column) = (&field.json, field.column_name());
        quote! {
            if let ::core::option::Option::Some(prefix) = ::zeste::query::meta::prefix_of(
                <#model as ::zeste::query::Schema>::KEY_PREFIXES,
                #column,
            ) {
                let integer = ::core::matches!(
                    ::zeste::query::meta::sql_type_of(<#model as ::zeste::query::Schema>::COLUMN_DEFS, #column),
                    "bigint" | "integer" | "smallint"
                );
                prefixed.push((#json, prefix, integer));
            }
        }
    });
    quote! {
        fn prefixed() -> ::std::vec::Vec<(&'static str, &'static str, bool)> {
            let mut prefixed = ::std::vec::Vec::new();
            #(#prefixed)*
            prefixed
        }
    }
}

/// `unique_sets`: each `unique(..)`, its fields' names and columns.
pub(super) fn unique_sets(def: &InputDef) -> TokenStream {
    let model = &def.model;
    let unique_sets = def.unique.iter().map(|set| {
        let pairs = set.iter().map(|&at| {
            let field = &def.fields[at];
            let (json, column) = (&field.json, field.column_name());
            quote!((#json, #column))
        });
        quote! {
            ::zeste::api::input::UniqueSet {
                table: <#model as ::zeste::query::Model>::TABLE,
                pk: <#model as ::zeste::query::Model>::PK,
                fields: ::std::vec![#(#pairs),*],
            }
        }
    });
    quote! {
        fn unique_sets() -> ::std::vec::Vec<::zeste::api::input::UniqueSet> {
            ::std::vec![#(#unique_sets),*]
        }
    }
}
