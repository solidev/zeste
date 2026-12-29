//! The items a serializer's derive writes, in the order they are written
//! (the order of the expansion; changing it is a change of its own):
//!
//! - `loaded.rs`: the `…Loaded` struct, what is batch-loaded for a page
//!   beside its rows, and `load`, which fills it (with `nested.rs`, a
//!   nested field's rows, and `annotations.rs`, the annotations' query);
//! - `checks.rs`: what a nested field asks of its child serializer,
//!   checked when the application compiles; the groups its rules name;
//! - `traits.rs`: `impl Serializer`, whose items are written by `defs.rs`
//!   (`FIELDS`, the fields a request may select), `aliases.rs`
//!   (`ALIASES`), `checks.rs` (`GROUPS`), `build.rs` (`columns`, the
//!   columns a selection reads, and `build`, a row into the output),
//!   `schema.rs` (`schema`, its OpenAPI object), `loaded.rs` (`load`);
//!   the parameters it declares;
//! - `schema.rs`: `ObjectSchema` and `JsonSchema`;
//! - `serialize.rs`: `Serialize`, the selected fields out;
//! - `deserialize.rs`: `Deserialize`, an answer read back (a test's).

mod aliases;
mod annotations;
mod build;
mod checks;
mod defs;
mod deserialize;
mod loaded;
mod nested;
mod schema;
mod serialize;
mod traits;

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::Ident;
use syn::ext::IdentExt;

use super::{Field, Kind, Readable, SerializerDef, nullable};

/// Every item of the serializer, in order.
pub(super) fn all(serializer: &SerializerDef) -> TokenStream {
    let pieces = [
        loaded::loaded(serializer),
        checks::nests(serializer),
        traits::serializer(serializer),
        traits::declares(serializer),
        schema::object_schema(serializer),
        serialize::serialize(serializer),
        deserialize::deserialize(serializer),
    ];
    quote!(#(#pieces)*)
}

/// The `…Loaded` struct's name (`StationOutLoaded`).
/// The name is captured, not an argument, so that it takes the call
/// site's span, not the struct name's (`format_ident!` gives an
/// argument's span to the name it writes).
fn loaded_name(serializer: &SerializerDef) -> Ident {
    let name = &serializer.ident;
    format_ident!("{name}Loaded")
}

/// `::zeste::api`, the path every item is written with.
fn api() -> TokenStream {
    quote!(::zeste::api)
}

impl Readable {
    /// The rule, as a `fn(Option<&Identity>) -> bool`.
    fn tokens(&self, api: &TokenStream) -> TokenStream {
        let mut checks = Vec::new();
        for (on, who) in [
            (self.staff, quote!(Staff)),
            (self.superuser, quote!(Superuser)),
            (self.authenticated, quote!(Authenticated)),
        ] {
            if on {
                checks.push(quote!(#api::Who::#who.accepts(user)));
            }
        }
        if !self.groups.is_empty() {
            let groups = &self.groups;
            checks.push(quote!(#api::Who::Group(&[#(#groups),*]).accepts(user)));
        }
        for with in &self.with {
            checks.push(quote!(#with(user)));
        }
        quote! {
            |user: ::core::option::Option<&#api::Identity>| -> bool { false #(|| #checks)* }
        }
    }
}

/// The prefix a field's value goes out with: a key column's whose model
/// has a prefix (`"stor_10"`), none otherwise.
fn key_prefix(serializer: &SerializerDef, field: &Field) -> TokenStream {
    let model = &serializer.model;
    match &field.kind {
        Kind::Column { column, with: None } => {
            let column = column.unraw().to_string();
            quote!(::zeste::query::meta::prefix_of(
                <#model as ::zeste::query::Schema>::KEY_PREFIXES,
                #column,
            ))
        }
        _ => quote!(::core::option::Option::<&'static str>::None),
    }
}

/// How to tell the field's value is null, when a null is left out of the
/// output (`skip_null`, or the serializer's `skip_nulls`).
fn null_check(serializer: &SerializerDef, field: &Field) -> Option<TokenStream> {
    nullable(&field.ty)
        .filter(|_| field.selection.skip_null.is_some() || serializer.args.skip_nulls)
}
