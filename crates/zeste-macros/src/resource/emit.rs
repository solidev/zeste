//! The items a resource's derive writes, in the order they are written
//! (the order of the expansion; changing it is a change of its own):
//!
//! - `behaviours.rs`: `__ZESTE_ACTIONS`, every action a rule may name; in
//!   `impl Resource`, `actions()` and the behaviours' hooks; the checks of
//!   the behaviours' columns;
//! - `resource.rs`: `impl Resource` itself (its types, constants, rules),
//!   from the pieces of the other files; `impl Writes` when the
//!   application does not write it;
//! - `query.rs`: the base query and the hidden fields of each mode, and
//!   the checks of `hide(..)`'s paths;
//! - `listing.rs`: a list's page, search and ordering, and a cursor's
//!   checks;
//! - `describe.rs`: what the documents read (description, title,
//!   options, exports) and the typed parameters;
//! - `nested.rs`: each nested form's constant, function and `HasForm`;
//! - `checks.rs`: the parameters' names, distinct, and the rules' actions,
//!   each one the resource answers;
//! - `creation.rs`: what a creation writes: every required column, no
//!   column a behaviour writes offered by a generated input, and
//!   `hooks_write(..)`'s names.

mod behaviours;
mod checks;
mod creation;
mod describe;
mod listing;
mod nested;
mod query;
mod resource;

use proc_macro2::TokenStream;
use quote::quote;

use super::{Checked, ResourceDef};

/// Every item of the resource, in order.
pub(super) fn all(def: &ResourceDef, checked: &Checked) -> TokenStream {
    let pieces = [
        behaviours::all_actions(def),
        resource::resource(def, checked),
        nested::forms(def, &checked.forms),
        nested::unfeatured(def),
        behaviours::checks(def),
        behaviours::set_checks(def),
        listing::cursor_checks(def),
        describe::declares(def),
        checks::names(def),
        checks::rules(def),
        query::hide_checks(def),
        creation::checks(def),
        resource::writes(def),
    ];
    quote!(#(#pieces)*)
}
