//! A model and values computed beside it, in one row: [`Query::also`].
//!
//! The query selects the model's columns, then the list's. Its type says
//! so ([`Also`]), and the rows are a pair: the model, and what the list
//! gives ([`Beside`]).

use std::marker::PhantomData;

use super::{Query, Readable, Select};
use crate::meta::Model;
use crate::path::SelectList;

/// The rows of a query that reads its model and a list `X` of values
/// beside it: `(M, value)`, or `(M, (a, b))` for a tuple.
#[derive(Debug, Clone, Copy)]
pub struct Also<X>(PhantomData<fn() -> X>);

/// A list of values read beside a model: a column or an expression, whose
/// value is read alone, or a tuple of them.
#[diagnostic::on_unimplemented(
    message = "`also` cannot tell the types of these values",
    label = "not a column, an expression, nor a tuple of them",
    note = "give it a path (`Station::region().name()`), an expression (`Station::name().similarity(..)`) or a tuple of them"
)]
pub trait Beside {
    /// What is read beside the model.
    type Values;
    /// How a row is cut.
    #[doc(hidden)]
    type Shape;
}

/// How a query's row is read: whole, as one value.
#[doc(hidden)]
#[derive(Debug, Clone, Copy)]
pub struct Whole;

/// A model, then the one value beside it.
#[doc(hidden)]
#[derive(Debug, Clone, Copy)]
pub struct ModelAndValue;

/// A model, then the tuple beside it.
#[doc(hidden)]
#[derive(Debug, Clone, Copy)]
pub struct ModelAndTuple;

impl<A> Beside for (A,) {
    type Values = A;
    type Shape = ModelAndValue;
}

macro_rules! beside {
    ($($name:ident),+) => {
        impl<$($name),+> Beside for ($($name,)+) {
            type Values = Self;
            type Shape = ModelAndTuple;
        }
    };
}

beside!(A, B);
beside!(A, B, C);
beside!(A, B, C, D);
beside!(A, B, C, D, E);
beside!(A, B, C, D, E, F);
beside!(A, B, C, D, E, F, G);
beside!(A, B, C, D, E, F, G, H);
beside!(A, B, C, D, E, F, G, H, I);
beside!(A, B, C, D, E, F, G, H, I, J);
beside!(A, B, C, D, E, F, G, H, I, J, K);
beside!(A, B, C, D, E, F, G, H, I, J, K, L);

impl<M, X: Beside> Readable<(M, X::Values)> for Query<M, Also<X>> {
    type Shape = X::Shape;
    fn as_select(&self) -> &Select {
        &self.select
    }
}

impl<M: Model> Query<M> {
    /// Reads other values beside each model, in the same query: a
    /// distance, a score, a column of a related table.
    ///
    /// ```ignore
    /// # // from: examples/queries/src/reading.rs#also
    /// let query = Query::<Reservation>::new()
    ///     .order_by([Reservation::id().asc()])
    ///     .also(Reservation::passenger().length());
    /// let rows: Vec<(Reservation, i32)> = db.rows(&query).await?;
    /// ```
    ///
    /// It takes what [`select`](Query::select) takes. One value is read
    /// alone, a tuple as a tuple (`Vec<(Reservation, (i32, i64))>`); the
    /// compiler holds the rows to their types. The query is filtered,
    /// ordered and counted afterwards as before.
    ///
    /// [`Query::extra`] is for a value under a name, which the branches of
    /// a union must give; Django's `annotate`, whose value is read here
    /// beside the object, not on it.
    pub fn also<L>(mut self, list: L) -> Query<M, Also<L::Out>>
    where
        L: SelectList,
        L::Out: Beside,
    {
        self.select.columns = M::COLUMNS.iter().map(|col| Self::read(col)).collect();
        self.select.columns.extend(list.into_items());
        Query {
            select: self.select,
            _m: PhantomData,
        }
    }
}
