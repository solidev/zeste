//! What a query's rows are read as: [`Output`], the type parameter of a
//! query that selected its columns, [`Selected`], a `Select` that remembers
//! it, and [`Readable`], what `Db::rows` accepts.

use std::marker::PhantomData;

use super::also::Whole;
use super::{Query, Select};
use crate::path::{ReadsRow, Untyped};

/// The rows of a typed list of columns, ready to be read: what
/// [`Query::into_select`] gives after a `select` of columns or of a tuple.
/// A `Select` for everything else (a sub-query, a union, its SQL).
#[derive(Debug, Clone)]
pub struct Selected<Out> {
    select: Select,
    _out: PhantomData<fn() -> Out>,
}

impl<Out> Selected<Out> {
    pub(super) fn new(select: Select) -> Self {
        Selected {
            select,
            _out: PhantomData,
        }
    }

    /// The same rows, read as whatever the caller asks: for a row type of
    /// one's own, which a tuple of columns cannot be held to.
    pub fn unchecked(self) -> Select {
        self.select
    }

    /// For `#[derive(Row)]`, whose struct says the rows' types.
    #[doc(hidden)]
    pub fn __typed(select: Select) -> Self {
        Selected::new(select)
    }
}

impl<Out> std::ops::Deref for Selected<Out> {
    type Target = Select;
    fn deref(&self) -> &Select {
        &self.select
    }
}

impl<Out> From<Selected<Out>> for Select {
    fn from(selected: Selected<Out>) -> Select {
        selected.select
    }
}

/// What a query's `Out` makes of its `Select`: itself when nothing says
/// the rows' types, a [`Selected`] that says them otherwise.
pub trait Output {
    /// The query, typed: a [`Select`] or a [`Selected`].
    type Select: Into<Select>;
    /// The query, typed.
    fn of(select: Select) -> Self::Select;
}

impl Output for Untyped {
    type Select = Select;
    fn of(select: Select) -> Select {
        select
    }
}

impl<A> Output for (A,) {
    type Select = Selected<(A,)>;
    fn of(select: Select) -> Self::Select {
        Selected::new(select)
    }
}

impl<A, B> Output for (A, B) {
    type Select = Selected<(A, B)>;
    fn of(select: Select) -> Self::Select {
        Selected::new(select)
    }
}

impl<A, B, C> Output for (A, B, C) {
    type Select = Selected<(A, B, C)>;
    fn of(select: Select) -> Self::Select {
        Selected::new(select)
    }
}

impl<A, B, C, D> Output for (A, B, C, D) {
    type Select = Selected<(A, B, C, D)>;
    fn of(select: Select) -> Self::Select {
        Selected::new(select)
    }
}

impl<A, B, C, D, E> Output for (A, B, C, D, E) {
    type Select = Selected<(A, B, C, D, E)>;
    fn of(select: Select) -> Self::Select {
        Selected::new(select)
    }
}

impl<A, B, C, D, E, F> Output for (A, B, C, D, E, F) {
    type Select = Selected<(A, B, C, D, E, F)>;
    fn of(select: Select) -> Self::Select {
        Selected::new(select)
    }
}

impl<A, B, C, D, E, F, G> Output for (A, B, C, D, E, F, G) {
    type Select = Selected<(A, B, C, D, E, F, G)>;
    fn of(select: Select) -> Self::Select {
        Selected::new(select)
    }
}

impl<A, B, C, D, E, F, G, H> Output for (A, B, C, D, E, F, G, H) {
    type Select = Selected<(A, B, C, D, E, F, G, H)>;
    fn of(select: Select) -> Self::Select {
        Selected::new(select)
    }
}

impl<A, B, C, D, E, F, G, H, I> Output for (A, B, C, D, E, F, G, H, I) {
    type Select = Selected<(A, B, C, D, E, F, G, H, I)>;
    fn of(select: Select) -> Self::Select {
        Selected::new(select)
    }
}

impl<A, B, C, D, E, F, G, H, I, J> Output for (A, B, C, D, E, F, G, H, I, J) {
    type Select = Selected<(A, B, C, D, E, F, G, H, I, J)>;
    fn of(select: Select) -> Self::Select {
        Selected::new(select)
    }
}

impl<A, B, C, D, E, F, G, H, I, J, K> Output for (A, B, C, D, E, F, G, H, I, J, K) {
    type Select = Selected<(A, B, C, D, E, F, G, H, I, J, K)>;
    fn of(select: Select) -> Self::Select {
        Selected::new(select)
    }
}

impl<A, B, C, D, E, F, G, H, I, J, K, L> Output for (A, B, C, D, E, F, G, H, I, J, K, L) {
    type Select = Selected<(A, B, C, D, E, F, G, H, I, J, K, L)>;
    fn of(select: Select) -> Self::Select {
        Selected::new(select)
    }
}

/// What rows can be read from, as `R`: a `Select`, as anything; a typed
/// one, as what reads its columns ([`ReadsRow`]); a query that selected
/// columns, a CTE's rows, a union, as the rows they say, which need not be
/// written.
#[diagnostic::on_unimplemented(
    message = "the rows of `{Self}` are not read as `{R}`",
    label = "these rows are of another type",
    note = "leave the rows' type out (`let rows = db.rows(&query).await?`): the query says it"
)]
pub trait Readable<R> {
    /// How a row is read: whole, or a model and values beside it.
    #[doc(hidden)]
    type Shape;
    /// The query read.
    fn as_select(&self) -> &Select;
}

impl<R> Readable<R> for Select {
    type Shape = Whole;
    fn as_select(&self) -> &Select {
        self
    }
}

impl<Out, R: ReadsRow<Out>> Readable<R> for Selected<Out> {
    type Shape = Whole;
    fn as_select(&self) -> &Select {
        &self.select
    }
}

/// A query that selected columns is read as its rows, which need not be
/// written: `db.rows(&query)` is a `Vec<Out>`, each element a `T` or, for
/// a value that may be null, an `Option<T>`.
impl<M, A> Readable<(A,)> for Query<M, (A,)> {
    type Shape = Whole;
    fn as_select(&self) -> &Select {
        &self.select
    }
}

macro_rules! readable_query {
    ($($name:ident),+) => {
        impl<M, $($name),+> Readable<($($name,)+)> for Query<M, ($($name,)+)> {
            type Shape = Whole;
            fn as_select(&self) -> &Select {
                &self.select
            }
        }
    };
}

readable_query!(A, B);

readable_query!(A, B, C);

readable_query!(A, B, C, D);

readable_query!(A, B, C, D, E);

readable_query!(A, B, C, D, E, F);

readable_query!(A, B, C, D, E, F, G);

readable_query!(A, B, C, D, E, F, G, H);

readable_query!(A, B, C, D, E, F, G, H, I);

readable_query!(A, B, C, D, E, F, G, H, I, J);

readable_query!(A, B, C, D, E, F, G, H, I, J, K);

readable_query!(A, B, C, D, E, F, G, H, I, J, K, L);
