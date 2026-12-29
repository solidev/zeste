//! `without(..)`: the operations a resource takes away, checked against
//! what it has (`check`: `destroy` with `delete`, the writes with an
//! input), and written as its `const WITHOUT` (`without`), which the
//! routes read to leave them out.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Error, Result};

use super::ResourceDef;

/// The operations an input serves.
const WRITES: [&str; 3] = ["create", "update", "partial_update"];

/// Each name of `without(..)` is one of the six operations, one the
/// resource would have, and its input stays used by one write.
pub(super) fn check(resource: &ResourceDef) -> Result<()> {
    let (name, without) = (&resource.name, &resource.args.without);
    let (delete, input) = (resource.args.delete, resource.args.input.is_some());
    for (operation, span) in without {
        if constant(operation).is_none() {
            return Err(Error::new(
                *span,
                format!(
                    "`{operation}` is not an operation: `without(..)` takes list, retrieve, \
                     create, update, partial_update or destroy"
                ),
            ));
        }
        if operation == "destroy" && !delete {
            return Err(Error::new(
                *span,
                format!("`{name}` has no `delete`: it has no destroy to take away"),
            ));
        }
        if WRITES.contains(&operation.as_str()) && !input {
            return Err(Error::new(
                *span,
                format!("`{name}` has no `input`: it has no {operation} to take away"),
            ));
        }
    }
    if input && WRITES.iter().all(|w| without.iter().any(|(o, _)| o == w)) {
        return Err(Error::new(
            name.span(),
            format!(
                "`{name}`'s input is used by no operation: `without(..)` takes away create, \
                 update and partial_update. Remove `input`, or keep one of them"
            ),
        ));
    }
    Ok(())
}

/// `const WITHOUT` of `impl Resource`: the operations taken away, each
/// written where it is named; nothing when none is.
pub(super) fn without(resource: &ResourceDef) -> TokenStream {
    let consts: Vec<syn::Ident> = resource
        .args
        .without
        .iter()
        .filter_map(|(operation, span)| Some(syn::Ident::new(constant(operation)?, *span)))
        .collect();
    if consts.is_empty() {
        return TokenStream::new();
    }
    quote! {
        const WITHOUT: ::zeste::api::Operations =
            ::zeste::api::Operations::NONE #(.union(::zeste::api::Operations::#consts))*;
    }
}

/// An operation's constant in `Operations`; `None` for a name that is no
/// operation.
fn constant(operation: &str) -> Option<&'static str> {
    Some(match operation {
        "list" => "LIST",
        "retrieve" => "RETRIEVE",
        "create" => "CREATE",
        "update" => "UPDATE",
        "partial_update" => "PARTIAL_UPDATE",
        "destroy" => "DESTROY",
        _ => return None,
    })
}
