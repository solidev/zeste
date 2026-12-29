//! The model's keys: its typed key's alias (`StationId`, the `Id<…>` of
//! its table, for `id: StationId`); `KeyByTable`, each key
//! declared by its table, for a relation declared apart
//! (`zeste::relations!`) to follow.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};

use crate::model::ModelDef;

/// The alias of a model's typed key (`StationId`): the key of its table.
pub(super) fn id_alias(model: &ModelDef) -> TokenStream {
    let Some(raw) = model.key().and_then(|key| key.raw_key.as_ref()) else {
        return TokenStream::new();
    };
    let (ident, vis, table) = (&model.ident, &model.vis, &model.table);
    let alias = format_ident!("{ident}Id");
    let doc = format!(
        "The key of a `{ident}`: the key of the table `{}`, the same type as \
         `zeste::table_key!(\"{}\")` where `{ident}` cannot be seen.",
        table.value(),
        table.value()
    );
    let tag = crate::util::table_key_type(&table.value(), &quote!(#raw));
    quote! {
        #[doc = #doc]
        #vis type #alias = ::zeste::db::Id<#tag>;
    }
}

/// `impl KeyByTable<name>` for each key declared by its table.
pub(super) fn by_table(model: &ModelDef) -> TokenStream {
    let q = quote!(::zeste::query);
    let ident = &model.ident;
    let impls = model.by_table.iter().map(|key| {
        let (column, target, target_key, nullable) =
            (&key.column, &key.table, &key.key, key.nullable);
        let name = crate::util::column_name_type(column);
        let along = match nullable {
            true => quote!(<N as #q::Nullity>::OrNull),
            false => quote!(N),
        };
        quote! {
            impl #q::KeyByTable<#name> for #ident {
                const COLUMN: &'static str = #column;
                const TABLE: &'static str = #target;
                const KEY: &'static str = #target_key;
                const NULLABLE: bool = #nullable;
                type Along<N: #q::Nullity> = #along;
            }
        }
    });
    quote!(#(#impls)*)
}
