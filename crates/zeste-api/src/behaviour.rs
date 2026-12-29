//! What several resources share: a behaviour (tracking, flags, content
//! compiled on a write).
//!
//! A behaviour adds to a resource what Django's abstract models and view
//! mixins did: what its writes set, filters, actions. A resource lists its
//! behaviours, `#[resource(behaviours(Tracking, Flags))]`; the derive
//! writes the calls, in that order, before the resource's own hooks
//! ([`Writes`](crate::Writes)). A behaviour needs columns
//! ([`COLUMNS`](Behaviour::COLUMNS)): a resource whose model lacks one
//! does not compile. Some of them it writes on every creation
//! ([`WRITES`](Behaviour::WRITES)), whatever the client sent: `Tracking`
//! needs and writes `created`; `Flags` needs `flags`, which the client
//! writes.
//!
//! A behaviour works on the write, not on the input: it reads and sets
//! columns of the `Insert` or the `Update` by name.

use std::future::Future;

use zeste_query::{Insert, Query, Update};

use crate::auth::Ctx;
use crate::error::ApiError;
use crate::resource::{Action, Resource};

/// A behaviour of the resource `R`: see the [module](self).
pub trait Behaviour<R: Resource>: 'static {
    /// The columns the model must have.
    const COLUMNS: &'static [&'static str] = &[];

    /// The columns every creation sets, whatever the client sent: an
    /// input generated from the model leaves them out, and they count as
    /// written for the required columns (`NOT NULL`, no default). Empty by
    /// default: a behaviour that says nothing writes nothing. A column
    /// written only when another one is sent (a compiled target, an
    /// image's size) is listed too: a value the client sent for it is
    /// overwritten.
    const WRITES: &'static [&'static str] = &[];

    /// The names of its [`actions`](Behaviour::actions): a rule of the
    /// resource naming an action is checked against them when compiling.
    /// A behaviour with actions lists them all: a debug build stops on one
    /// it forgot, when the resource's routes are made.
    const ACTIONS: &'static [&'static str] = &[];

    /// What it reads from the query string ([`crate::parameters`]): `()`
    /// for nothing. The resource lists them with its own, reads them
    /// before a list, and the document shows them.
    type Parameters: crate::parameters::Parameters;

    /// Before an insert.
    fn creating(
        _ctx: &Ctx,
        insert: Insert<R::Model>,
    ) -> impl Future<Output = Result<Insert<R::Model>, ApiError>> + Send {
        async move { Ok(insert) }
    }

    /// Before an update of `current`.
    fn updating(
        _ctx: &Ctx,
        _current: &R::Model,
        update: Update<R::Model>,
    ) -> impl Future<Output = Result<Update<R::Model>, ApiError>> + Send {
        async move { Ok(update) }
    }

    /// Filters of its own on a list, from its parameters.
    fn filter(query: Query<R::Model>, _params: &Self::Parameters) -> Query<R::Model> {
        query
    }

    /// Actions of its own.
    fn actions() -> Vec<Action<R>> {
        Vec::new()
    }
}

/// The actions of `B` on `R`, each checked to be in its
/// [`ACTIONS`](Behaviour::ACTIONS) (what the rules were checked against).
pub fn listed_actions<R: Resource, B: Behaviour<R>>() -> Vec<Action<R>> {
    let actions = B::actions();
    for action in &actions {
        debug_assert!(
            B::ACTIONS.contains(&action.name),
            "the behaviour {} has the action `{}` and does not list it in its ACTIONS",
            std::any::type_name::<B>(),
            action.name
        );
    }
    actions
}

/// Does `columns` hold every one of `needed`? For the derive's check.
pub const fn has_columns(columns: &[&str], needed: &[&str]) -> bool {
    let mut i = 0;
    while i < needed.len() {
        let mut found = false;
        let mut j = 0;
        while j < columns.len() {
            if same(columns[j], needed[i]) {
                found = true;
            }
            j += 1;
        }
        if !found {
            return false;
        }
        i += 1;
    }
    true
}

const fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}
