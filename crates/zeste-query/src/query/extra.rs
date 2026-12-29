//! [`Extra`]: a value a query adds beside its model's columns, declared
//! once as a constant so that the query that sets it and the one that
//! reads it agree on its name and type.

use std::marker::PhantomData;

use super::{Branches, ModelRows, Query};
use crate::expr::Expr;
use crate::meta::Model;
use crate::path::Typed;

/// A value a query adds to its rows beside the model's columns, declared
/// once with its name and its type:
///
/// ```ignore
/// # // from: examples/queries/src/combining.rs#extra
/// const SCORE: Extra<i64> = Extra::new("score");
///
/// let found = SCORE.union([(exact, func::int(2)), (near, func::int(1))]);
/// let best = found.order_by([SCORE.value().desc(), Station::id().asc()]);
/// ```
///
/// The query that sets it and the one that reads it use the same
/// constant: a name misspelt, or a value of another type, does not
/// compile.
#[derive(Debug)]
pub struct Extra<T> {
    pub(super) name: &'static str,
    _t: PhantomData<fn() -> T>,
}

impl<T> Clone for Extra<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Extra<T> {}

impl<T> Extra<T> {
    /// The extra value `name`, of type `T`: a constant, once.
    pub const fn new(name: &'static str) -> Self {
        Extra {
            name,
            _t: PhantomData,
        }
    }

    /// Its name, the column it is read under.
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// The value, in a query that has it (set by [`Query::extra`], or the
    /// union of such queries): to order by, to filter on, to select.
    pub fn value(&self) -> Typed<T> {
        Typed::new(Expr::Extra(self.name.to_owned()))
    }

    /// The union of these queries, each with its value of this extra
    /// (`UNION`): the branches agree on it by construction.
    pub fn union<M: Model, Out: ModelRows, const N: usize>(
        self,
        branches: [(Query<M, Out>, Typed<T>); N],
    ) -> Query<M, Out>
    where
        [(); N]: Branches,
    {
        self.united(branches, false)
    }

    /// The same without removing anything (`UNION ALL`).
    pub fn union_all<M: Model, Out: ModelRows, const N: usize>(
        self,
        branches: [(Query<M, Out>, Typed<T>); N],
    ) -> Query<M, Out>
    where
        [(); N]: Branches,
    {
        self.united(branches, true)
    }

    fn united<M: Model, Out, const N: usize>(
        self,
        branches: [(Query<M, Out>, Typed<T>); N],
        all: bool,
    ) -> Query<M, Out> {
        // Two or more: `Branches`, asked by the two public functions.
        let parts = branches
            .into_iter()
            .map(|(query, value)| query.extra(self, value).select)
            .collect();
        Query::of_parts(parts, all)
    }
}
