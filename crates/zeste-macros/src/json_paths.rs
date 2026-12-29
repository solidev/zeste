//! `#[derive(JsonPaths)]` and `#[zeste::json]`: the node of a type held in
//! a JSON column, one method per key, the keys as serde writes them.
//!
//! - `keys.rs`: a struct's keys, from serde's attributes (read by the
//!   `JsonSchema` derive's parser, so that the schema, the JSON and the
//!   paths cannot disagree), and what each method gives;
//! - `emit.rs`: the node struct (`StatsAt<N>`), `impl JsonPaths`, its
//!   `Deref` and its methods;
//! - `attribute.rs`: `#[zeste::json]`, serde's derives, `JsonSchema` and
//!   `JsonPaths` written above the item.
//!
//! A struct with named fields has a method per key; any other type (an
//! enum, a tuple struct) is a node without keys (`JsonAt<Self, N>`:
//! `is_null`, `value`, `contains_json`, `eq`).

mod attribute;
mod emit;
mod keys;

use proc_macro2::TokenStream;
use syn::{Data, DeriveInput, Error, Fields, Result};

pub use attribute::attribute;

/// `#[derive(JsonPaths)]`.
pub fn derive(input: &DeriveInput) -> Result<TokenStream> {
    if input.generics.params.iter().next().is_some() {
        return Err(Error::new_spanned(
            &input.generics,
            "`JsonPaths` on a generic type is not offered: hold a type without parameters \
             in a JSON column (a struct of each kind)",
        ));
    }
    let container = crate::schema::parse_container(input)?;
    keys::check_container(&container)?;
    match &input.data {
        Data::Struct(data) if matches!(data.fields, Fields::Named(_)) => {
            let keys = keys::keys(&data.fields, &container)?;
            Ok(emit::with_keys(input, &keys))
        }
        _ => Ok(emit::without_keys(input)),
    }
}
