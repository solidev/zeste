//! The items a model's derive writes, in the order they are written (the
//! order of the expansion; changing it is a change of its own):
//!
//! - `schema.rs`: `Unscoped`, and `impl Schema`: the columns' definitions,
//!   the link tables, the indexes, uniques, checks, relations, docs and key
//!   prefixes `zeste check` and the migrations read;
//! - `keys.rs`: the key's alias (`StationId`), the keys by table;
//! - `tree.rs`: a tree's walks, for `#[model(tree = "parent")]`;
//! - `writes.rs`: the behaviours' and hooks' calls, the key; `object.rs`:
//!   the column enum, `insert`, `save`, `update`, `refresh`, `delete`;
//!   `uniques.rs`: the enum of the uniques; `object_trait.rs`: `impl Object`;
//! - `traits.rs`: `impl Model`, `FromRow`, `Navigable`, `FromPartialRow`;
//! - `relations.rs`: each relation's hop (a static), and the relations a
//!   model is given back from here;
//! - `path.rs`: the model's path type (`StationPath`), with a method per
//!   column and relation, the aggregates; the same methods on the model,
//!   from its root;
//! - `columns.rs`: the columns' types (`ColumnValue`), and the model's
//!   macro, which the attributes generating fields from it call.

mod columns;
mod keys;
mod object;
mod object_trait;
mod path;
mod relations;
mod schema;
mod traits;
mod tree;
mod uniques;
mod writes;

use proc_macro2::TokenStream;
use quote::quote;

use super::ModelDef;

/// Every item of the model, in order.
pub(super) fn all(model: &ModelDef) -> TokenStream {
    let pieces = [
        schema::unscoped(model),
        schema::schema(model),
        keys::id_alias(model),
        tree::starts(model),
        writes::writes(model),
        traits::model(model),
        traits::from_row(model),
        traits::navigable(model),
        traits::from_partial_row(model),
        relations::hops(model),
        columns::column_values(model),
        columns::defaults(model),
        columns::formats(model),
        keys::by_table(model),
        path::path(model),
        path::from_root(model),
        columns::columns_macro(model),
    ];
    quote!(#(#pieces)*)
}
