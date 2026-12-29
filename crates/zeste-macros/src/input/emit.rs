//! The items an input's derive writes, in the order they are written (the
//! order of the expansion; changing it is a change of its own):
//!
//! - `names.rs`: the `…Field` enum of the fields by their name in the
//!   body, and its `FieldName`; the `COLUMNS` the fields write;
//! - `impl Input`, written here from its methods: `read.rs` (`parse`: the
//!   body read and checked), `validate.rs` (`foreign_keys`, `prefixed`,
//!   `unique_sets`: what the API checks against the database once the body
//!   is read), `schema.rs` (`schema`: the OpenAPI object), `writes.rs`
//!   (`insert`, `update`, `links`).

mod names;
mod read;
mod schema;
mod validate;
mod writes;

use proc_macro2::TokenStream;
use quote::quote;

use super::InputDef;

/// Every item of the input, in order.
pub(super) fn all(def: &InputDef) -> TokenStream {
    let pieces = [names::field_enum(def), names::field_name(def), input(def)];
    quote!(#(#pieces)*)
}

/// `impl Input`: what the API's writes call, in the order of the trait.
fn input(def: &InputDef) -> TokenStream {
    let (name, model) = (&def.ident, &def.model);
    let columns = names::columns(def);
    let methods = [
        read::parse(def),
        validate::foreign_keys(def),
        validate::prefixed(def),
        schema::schema(def),
        validate::unique_sets(def),
        writes::insert(def),
        writes::update(def),
        writes::links(def),
    ];
    quote! {
        impl ::zeste::api::Input for #name {
            type Model = #model;

            #columns

            #(#methods)*
        }
    }
}
