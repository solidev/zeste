//! The items a row of a model's derive writes, in the order they are
//! written (the order of the expansion; changing it is a change of its
//! own):
//!
//! - `build.rs`: the select list (`columns()`, built once with each
//!   field's prefix), `NestedRow` (its width, its columns from a prefix),
//!   and `FromRow`, each field read from where its columns start;
//! - `traits.rs`: what makes it a query's output (`RowOf`, `ReadsRow`,
//!   `Output`, `Readable`);
//! - `nests.rs`: `Nests`, where it may be nested;
//! - `cte.rs` (beside this file): `CteRow` and its columns' struct;
//! - `schema.rs`: `ObjectSchema` and `JsonSchema`;
//! - `wire.rs`: `Deserialize` and `Serialize`, the keys with their prefix.

mod build;
mod nests;
mod schema;
mod traits;
mod wire;

use proc_macro2::TokenStream;
use quote::quote;
use syn::Path;

use super::{RowDef, cte};

/// Every item of a row of `model`, in order.
pub(super) fn all(row: &RowDef, model: &Path) -> TokenStream {
    let pieces = [
        build::inherent(row, model),
        traits::row_of(row, model),
        build::nested_row(row, model),
        nests::nests(row, model),
        cte::of_model(row),
        traits::output(row, model),
        build::from_row(row),
        schema::schema(row, model),
        wire::deserialize(row),
        wire::serialize(row),
    ];
    quote!(#(#pieces)*)
}
