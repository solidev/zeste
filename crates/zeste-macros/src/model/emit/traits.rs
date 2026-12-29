//! The traits every model has: `Model` (its table, key, columns and how
//! they are read, its key's kind and prefix), `FromRow` and
//! `FromPartialRow` (a row of `SELECT` in the order of `COLUMNS`, or of
//! the columns asked for), `Navigable` (its path type, and the names a
//! relation declared apart cannot take).

use proc_macro2::TokenStream;
use quote::{format_ident, quote};

use crate::model::ModelDef;

/// The names of the methods the path and the model have whatever their
/// columns: a relation declared apart cannot take them.
const OWN_NAMES: [&str; 22] = [
    "root",
    "via",
    "__prefix",
    "any",
    "count",
    "rows",
    "filter",
    "sum",
    "avg",
    "min",
    "max",
    "insert",
    "insert_raw",
    "save",
    "save_raw",
    "update",
    "update_raw",
    "refresh",
    "delete",
    "delete_cascade",
    "__insert",
    "__update",
];

/// The same, for a tree's walks.
const TREE_NAMES: [&str; 10] = [
    "descendants",
    "tree",
    "tree_by_text",
    "ancestors_of",
    "descendants_of",
    "subtree",
    "ancestry",
    "subtree_where",
    "ancestry_where",
    "paths",
];

/// `impl Model`.
pub(super) fn model(model: &ModelDef) -> TokenStream {
    let q = quote!(::zeste::query);
    let (ident, table, pk) = (&model.ident, &model.table, &model.pk);
    let database = model
        .args
        .database
        .as_ref()
        .map(|name| quote!(const DATABASE: &'static str = #name;));
    let column_names = model.columns.iter().map(|c| &c.name);
    let column_reads = model.columns.iter().filter_map(|c| {
        let (name, read) = (&c.name, c.schema.read.as_ref()?);
        Some(quote!((#name, #read)))
    });
    // A uuid key the code does not give is made on insert.
    let key_kind = model
        .key()
        .filter(|c| c.schema.sql_type == "uuid" && !model.args.manual_key)
        .map(|_| quote!(const KEY_KIND: #q::KeyKind = #q::KeyKind::Uuid;));
    let prefix_const = model.args.prefix.as_ref().map(|prefix| {
        quote!(const PREFIX: ::core::option::Option<&'static str> = ::core::option::Option::Some(#prefix);)
    });
    let creation = super::columns::creation(model);
    quote! {
        impl #q::Model for #ident {
            const TABLE: &'static str = #table;
            const PK: &'static str = #pk;
            #database
            const COLUMNS: &'static [&'static str] = &[#(#column_names),*];
            const COLUMN_READS: &'static [(&'static str, &'static str)] = &[#(#column_reads),*];
            #key_kind
            #prefix_const
            #creation
        }
    }
}

/// `impl FromRow`: the columns read from `start`, in their order.
pub(super) fn from_row(model: &ModelDef) -> TokenStream {
    let ident = &model.ident;
    let fields = model.columns.iter().enumerate().map(|(i, c)| {
        let field = &c.field;
        quote!(#field: ::zeste::db::get(row, start + #i)?)
    });
    quote! {
        impl ::zeste::db::FromRow for #ident {
            fn from_row(
                row: &::zeste::db::Row,
                start: usize,
            ) -> ::core::result::Result<Self, ::zeste::db::Error> {
                ::core::result::Result::Ok(#ident { #(#fields),* })
            }
        }
    }
}

/// `impl Navigable`: the model's path type, and its names.
pub(super) fn navigable(model: &ModelDef) -> TokenStream {
    let q = quote!(::zeste::query);
    let ident = &model.ident;
    let path_struct = format_ident!("{ident}Path");
    let mut own_names: Vec<String> = model.columns.iter().map(|c| c.method.to_string()).collect();
    own_names.extend(model.relations.iter().map(|r| r.name.to_string()));
    own_names.extend(OWN_NAMES.map(str::to_owned));
    if model.args.tree.is_some() {
        own_names.extend(TREE_NAMES.map(str::to_owned));
    }
    quote! {
        impl #q::Navigable for #ident {
            type Path<N: #q::Nullity> = #path_struct<N>;
            const NAMES: &'static [&'static str] = &[#(#own_names),*];

            fn at<N: #q::Nullity>(prefix: #q::Prefix) -> #path_struct<N> {
                #path_struct(prefix, ::core::marker::PhantomData)
            }
        }
    }
}

/// `impl FromPartialRow`: the columns present read, the others at their
/// default.
pub(super) fn from_partial_row(model: &ModelDef) -> TokenStream {
    let ident = &model.ident;
    let fields = model.columns.iter().map(|c| {
        let (field, name) = (&c.field, &c.name);
        quote! {
            #field: match present.iter().position(|column| *column == #name) {
                ::core::option::Option::Some(at) => ::zeste::db::get(row, start + at)?,
                ::core::option::Option::None => ::core::default::Default::default(),
            }
        }
    });
    quote! {
        impl ::zeste::db::FromPartialRow for #ident {
            fn from_partial_row(
                row: &::zeste::db::Row,
                start: usize,
                present: &[&'static str],
            ) -> ::core::result::Result<Self, ::zeste::db::Error> {
                ::core::result::Result::Ok(#ident { #(#fields),* })
            }
        }
    }
}
