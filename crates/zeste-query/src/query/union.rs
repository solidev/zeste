//! Unions: [`Query::union`] of two queries of one model (a query of that
//! model), or of queries that select the same columns (a [`Union`]).
//!
//! Which of the two a union is is said by [`Unite`], whose impls pick the
//! output type; [`Branches`], [`ModelRows`] and [`UnionRow`] are the
//! bounds that turn a wrong union into a compile error in words.

use std::marker::PhantomData;

use super::{Query, Readable, Select, Source};
use crate::expr::{Cond, Expr};
use crate::meta::Model;
use crate::path::{OrderItem, SelectItem, Untyped};
use crate::row::CteRow;

/// The numbers of branches a union can have: two or more (up to
/// sixteen). Implemented for `[(); N]`; never by an application.
#[diagnostic::on_unimplemented(
    message = "a union has two branches or more (sixteen at most)",
    label = "this many branches",
    note = "for one query, set the value with `.extra(..)`; for more than sixteen, unite two unions"
)]
pub trait Branches {}

macro_rules! branches {
    ($($n:literal)*) => { $(impl Branches for [(); $n] {})* };
}

branches!(2 3 4 5 6 7 8 9 10 11 12 13 14 15 16);

/// The rows of a query of the model, not columns of its own: what a union
/// made by an [`Extra`](super::Extra) unites. Implemented by [`Untyped`] only.
#[diagnostic::on_unimplemented(
    message = "a union with an extra unites the model's rows, and this branch selects `{Self}`",
    label = "a branch that selects its own columns",
    note = "select after the union: `SCORE.union([…]).select(…)`"
)]
pub trait ModelRows {}

impl ModelRows for Untyped {}

/// What a query can be united with ([`Query::union`]), and what the union
/// is: two queries of one model that read its rows give a query of the
/// model; two queries that select the same columns give a [`Union`] of
/// them. zeste's two impls; never an application's.
#[diagnostic::on_unimplemented(
    message = "`{Self}` and `{Other}` are not two branches of one union",
    label = "they do not read the same rows",
    note = "the branches of a union read the same rows: both the model's (`Query<Station>`, then select after the union: `a.union(b).select(…)`), or both the same selected columns (the same tuple, or the same row's columns)"
)]
pub trait Unite<Other> {
    /// The union.
    type Output;
    #[doc(hidden)]
    fn unite(self, other: Other, all: bool) -> Self::Output;
}

/// Nothing: what every query is "united" with, so that `Unite` has two
/// impls for a query, and rustc does not take the other branch's type from
/// the only one, saying "mismatched types" where `Unite`'s sentence is
/// meant.
#[doc(hidden)]
pub enum Apart {}

impl<M, Out> Unite<Apart> for Query<M, Out> {
    type Output = Apart;
    fn unite(self, other: Apart, _: bool) -> Apart {
        other
    }
}

impl<M: Model> Unite<Query<M>> for Query<M> {
    type Output = Query<M>;
    fn unite(self, other: Query<M>, all: bool) -> Query<M> {
        Query::of_parts(vec![self.select, other.select], all)
    }
}

impl<M: Model, N: Model, Out: UnionRow> Unite<Query<N, Out>> for Query<M, Out> {
    type Output = Union<Out>;
    fn unite(self, other: Query<N, Out>, all: bool) -> Union<Out> {
        Union::of(self.select).joined(other.select, all)
    }
}

/// Rows a [`Union`] of selected columns reads: a tuple, or a
/// `#[derive(Row)]` struct (the derive implements it). A row that names
/// its columns (`CteRow`) gives them to the union, to be read typed
/// (`union.c().name()`).
#[diagnostic::on_unimplemented(
    message = "a union of two models unites selected columns, and these branches read the model's rows (`{Self}`)",
    label = "the rows of another model than the other branch's",
    note = "unite queries of one model, or select the same columns in each branch: `a.select(Station::name()).union(b.select(Region::name()))`"
)]
pub trait UnionRow {
    /// The columns' names, when the row names them.
    #[doc(hidden)]
    const NAMES: Option<&'static [&'static str]> = None;
}

macro_rules! union_row {
    ($($name:ident),+) => {
        impl<$($name),+> UnionRow for ($($name,)+) {}
    };
}

union_row!(A);

union_row!(A, B);

union_row!(A, B, C);

union_row!(A, B, C, D);

union_row!(A, B, C, D, E);

union_row!(A, B, C, D, E, F);

union_row!(A, B, C, D, E, F, G);

union_row!(A, B, C, D, E, F, G, H);

union_row!(A, B, C, D, E, F, G, H, I);

union_row!(A, B, C, D, E, F, G, H, I, J);

union_row!(A, B, C, D, E, F, G, H, I, J, K);

union_row!(A, B, C, D, E, F, G, H, I, J, K, L);

/// The name a union of selected rows is read under: `united.name`.
const UNITED: &str = "united";

/// The rows of queries that select the same columns, `Out`, of one model
/// or of several: what `a.union(b)` gives when `a` and `b` select them.
/// Read as `Out` (`db.rows(&union)`, nothing written), united with more
/// queries, limited; for a row that names its columns, filtered and
/// ordered by them (`union.c()`).
///
/// ```ignore
/// # // from: examples/queries/src/combining.rs#union
/// let names = Query::<Station>::new()
///     .select(Station::name())
///     .union(Query::<Region>::new().select(Region::name()));
/// let rows = db.rows(&names).await?; // a Vec<(String,)>
/// ```
pub struct Union<Out> {
    select: Select,
    _out: PhantomData<fn() -> Out>,
}

impl<Out> Clone for Union<Out> {
    fn clone(&self) -> Self {
        Union {
            select: self.select.clone(),
            _out: PhantomData,
        }
    }
}

impl<Out> std::fmt::Debug for Union<Out> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.select.fmt(f)
    }
}

impl<Out: UnionRow> Union<Out> {
    fn of(first: Select) -> Self {
        let source = Source::Rows {
            parts: vec![(first, false)],
            names: Out::NAMES,
        };
        let mut select = Select::from_source(source, &[]);
        select.columns = vec![SelectItem {
            expr: Expr::Raw("*"),
            alias: None,
        }];
        Union {
            select,
            _out: PhantomData,
        }
    }

    fn joined(mut self, part: Select, all: bool) -> Self {
        if let Source::Rows { parts, .. } = &mut self.select.source {
            parts.push((part, all));
        }
        self
    }

    /// These rows and those of `other`, which selects the same columns,
    /// each once (`UNION`).
    pub fn union<N: Model>(self, other: Query<N, Out>) -> Self {
        self.joined(other.select, false)
    }

    /// The same without removing anything (`UNION ALL`).
    pub fn union_all<N: Model>(self, other: Query<N, Out>) -> Self {
        self.joined(other.select, true)
    }
}

impl<Out> Union<Out> {
    /// Keeps the rows that match a condition on the union's columns
    /// ([`Union::c`]).
    pub fn filter(mut self, cond: Cond) -> Self {
        self.select.filters.push(cond);
        self
    }

    /// Orders the rows by the union's columns ([`Union::c`]).
    pub fn order_by(mut self, order: impl IntoIterator<Item = OrderItem>) -> Self {
        self.select.order.extend(order);
        self
    }

    /// At most `n` rows.
    pub fn limit(mut self, n: u64) -> Self {
        self.select.limit = Some(n);
        self
    }

    /// The rows after the first `n`.
    pub fn offset(mut self, n: u64) -> Self {
        self.select.offset = Some(n);
        self
    }
}

impl<R: CteRow + UnionRow> Union<R> {
    /// The union's columns, typed by the row's fields: to filter and order
    /// by (`places.c().name()`).
    pub fn c(&self) -> R::Columns {
        R::columns_of(UNITED)
    }
}

impl<Out> std::ops::Deref for Union<Out> {
    type Target = Select;
    fn deref(&self) -> &Select {
        &self.select
    }
}

impl<Out> From<Union<Out>> for Select {
    fn from(union: Union<Out>) -> Select {
        union.select
    }
}

impl<Out> Readable<Out> for Union<Out> {
    type Shape = super::also::Whole;
    fn as_select(&self) -> &Select {
        &self.select
    }
}
