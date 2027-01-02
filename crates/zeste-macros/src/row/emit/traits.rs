//! What makes a row a query's output: `RowOf<Model>` (its columns are
//! selected on that model's queries only, `Query::select`), `ReadsRow`
//! and `Output` (a query that selects its columns gives these rows),
//! `Readable` (such a query is read as these rows), `ChunkRow` (and so
//! are its chunks).

use proc_macro2::TokenStream;
use quote::quote;
use syn::Path;

use crate::row::RowDef;

/// `RowOf<Model>`: the row reads `model`'s queries.
pub(super) fn row_of(row: &RowDef, model: &Path) -> TokenStream {
    let name = &row.ident;
    quote!(impl ::zeste::query::RowOf<#model> for #name {})
}

/// `ReadsRow`, `Output`, `Readable` and `ChunkRow` for a query of the
/// model that selects it.
pub(super) fn output(row: &RowDef, model: &Path) -> TokenStream {
    let (name, q) = (&row.ident, quote!(::zeste::query));
    quote! {
        impl #q::ReadsRow<#name> for #name {}

        impl #q::Output for #name {
            type Select = #q::Selected<#name>;
            fn of(select: #q::Select) -> #q::Selected<#name> {
                #q::Selected::__typed(select)
            }
        }

        impl #q::Readable<#name> for #q::Query<#model, #name> {
            type Shape = #q::Whole;
            fn as_select(&self) -> &#q::Select {
                #q::Query::as_select(self)
            }
        }

        impl #q::ChunkRow<#model> for #name {
            type Row = #name;
        }
    }
}
