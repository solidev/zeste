//! [`Within`]: the parents a request was checked under, and the filter
//! and the key they put on the resource's query and input; what the
//! handlers read ([`Ctx::parents`], [`Ctx::form`]).

use zeste_query::{Insert, Model, Query};

use super::{Applied, Within};
use crate::auth::Ctx;

impl std::fmt::Debug for Within {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Within")
            .field("form", &self.form)
            .field("parents", &self.parents)
            .finish()
    }
}

impl Within {
    /// `query` restricted to the last parent's objects, when it is a
    /// query of the nested resource's model.
    pub(crate) fn filter<M: Model + 'static>(&self, query: Query<M>) -> Query<M> {
        match self.applied.downcast_ref::<Applied<M>>() {
            Some(applied) => match (applied.filter)(query.clone(), &applied.key) {
                Some(filtered) => filtered,
                None => query.filter(zeste_query::Cond::Const(false)),
            },
            None => query,
        }
    }

    /// `insert` giving the child's column the last parent's key.
    pub(crate) fn set<M: 'static>(&self, insert: Insert<M>) -> Insert<M> {
        match self.applied.downcast_ref::<Applied<M>>() {
            Some(applied) => match (applied.set)(insert.clone(), &applied.key) {
                Some(set) => set,
                None => insert,
            },
            None => insert,
        }
    }
}

impl Ctx {
    /// The parents of a nested route this request was given, each by its
    /// segment and its key as the URL has it (`[("train", "3")]`), the
    /// outermost first. Empty on a resource's own routes.
    pub fn parents(&self) -> &[(&'static str, String)] {
        match &self.within {
            Some(within) => &within.parents,
            None => &[],
        }
    }

    /// The nested form this request was served by (`train`), if any.
    pub fn form(&self) -> Option<&'static str> {
        self.within.as_ref().map(|within| within.form)
    }
}

/// Whether `ZESTE_NESTED_ROUTES=off` turns every nested route off. A
/// value that does not read is said by `check` and when the application
/// starts, and turns nothing off.
pub fn switched_off() -> bool {
    zeste_db::settings::nested_routes_off().unwrap_or(false)
}
