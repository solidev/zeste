//! `Query<M>`: the query typed by its model. `Select`: its untyped form,
//! the one the resolver renders. Simple and recursive CTEs.
//!
//! [`Query`] and its builders (`filter`, `select`, `order_by`, `limit`…)
//! are here; the rest by concern: `select.rs` ([`Select`], where its rows
//! come from), `read.rs` (what a query becomes to be read: a count, keys,
//! some columns, a relation's rows), `found.rs` (a page's rows found before
//! they are ordered), `extra.rs` ([`Extra`]), `union.rs`
//! ([`Union`] and the traits that type a union), `selected.rs` ([`Output`],
//! [`Selected`], [`Readable`]), `cte.rs` ([`Cte`], [`CteRef`]), `write.rs`
//! ([`Update`], [`Insert`], [`Delete`]), `conflict.rs` (an insert's `ON
//! CONFLICT`, for the upserts and bulk writes), `conflicts.rs` ([`Conflicts`],
//! a bulk insert's), `many.rs` (statements of many rows).

mod also;
mod chunk;
mod conflict;
mod conflicts;
mod cte;
mod extra;
mod found;
mod lock;
mod many;
mod order;
mod read;
mod select;
mod selected;
mod union;
mod write;

pub use also::{Also, Beside, ModelAndTuple, ModelAndValue, Whole};
pub use chunk::ChunkRow;
pub use conflict::{OnConflict, Set, Target};
pub use conflicts::Conflicts;
pub(crate) use cte::CteBody;
pub use cte::{Cte, CteRef, CteRows, TextColumns};
pub use extra::Extra;
pub(crate) use found::Found;
pub use many::{ArrayColumn, InsertMany, UpdateMany, size_of};
pub use order::OrderKeys;
pub use select::Select;
pub(crate) use select::{ExplicitJoin, Source};
pub use selected::{Output, Readable, Selected};
pub use union::{Apart, Branches, ModelRows, Union, UnionRow, Unite};
pub use write::{Delete, Insert, Update};

use std::marker::PhantomData;

use crate::dialect::Dialect;
use crate::error::Error;
use crate::expr::{Cond, Expr};
use crate::meta::{Model, Unscoped};
use crate::path::{OrderItem, SelectList, Typed, Untyped};
use crate::render::Sql;

/// A query on model `M`.
///
/// `Out` is what its rows are when it selects columns: `(String, i64)`
/// after `.select((Journey::code(), Journey::origin_id()))`. It changes
/// at `select` and nowhere else: a filter, an order, a limit leave the
/// query's type as it is, whatever their number. Without a `select`, the
/// rows are the model's ([`Untyped`]), and `Query<M>` is the whole type.
#[derive(Debug)]
pub struct Query<M, Out = Untyped> {
    select: Select,
    _m: PhantomData<fn() -> (M, Out)>,
}

// By hand: `derive(Clone)` would require `M: Clone`, for no reason.
impl<M, Out> Clone for Query<M, Out> {
    fn clone(&self) -> Self {
        Query {
            select: self.select.clone(),
            _m: PhantomData,
        }
    }
}

impl<M: Unscoped> Default for Query<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<M: Model> Query<M> {
    /// A query on every row of the model. Not available for a scoped model,
    /// which has no default: see [`Unscoped`].
    pub fn new() -> Self
    where
        M: Unscoped,
    {
        Self::all()
    }

    /// A query on every row of the model, said explicitly: what a scoped
    /// model's own scopes are built from, and how to ask for all of its rows.
    pub fn all() -> Self {
        Query {
            select: Select {
                default_reads: M::COLUMN_READS,
                ..Select::from_source(Source::Table(M::TABLE), M::COLUMNS)
            },
            _m: PhantomData,
        }
    }
}

impl<M: Model, Out> Query<M, Out> {
    /// Adds a condition (successive calls combine with `AND`).
    pub fn filter(mut self, cond: Cond) -> Self {
        self.select.filters.push(cond);
        self
    }

    /// Every row except those matching `cond`, as Django's `exclude`: a
    /// row where `cond` is unknown (a NULL column, no related row) does not
    /// match it, and is kept.
    ///
    /// Not the same as `filter(!cond)`, which is plain SQL: there the row
    /// must make the negation true, and a NULL makes neither true.
    pub fn exclude(mut self, cond: Cond) -> Self {
        self.select.filters.push(Cond::NotTrue(Box::new(cond)));
        self
    }

    /// Replaces the columns read (by default: those of the model).
    ///
    /// A column or a tuple of columns says what the rows are: the query
    /// becomes a `Query<M, (A, B)>`, and its rows are read as a tuple that
    /// reads them.
    ///
    /// A `#[derive(Row)]` struct's columns (`StationSheet::columns()`) make
    /// its rows that struct, on a query of its model only.
    pub fn select<L: SelectList>(mut self, columns: L) -> Query<M, L::Out>
    where
        L::Out: crate::row::RowOf<M>,
    {
        self.select.columns = columns.into_items();
        Query {
            select: self.select,
            _m: PhantomData,
        }
    }

    /// Adds a value to each row beside the model's columns, under the
    /// name of an [`Extra`] declared once: what tells the branches of a
    /// [`Query::union`] apart (a score, an origin). Read it back with
    /// [`Extra::value`], to order by it.
    pub fn extra<T, N>(mut self, extra: Extra<T>, value: Typed<T, N>) -> Self {
        self.select.extras.retain(|(n, _)| n != extra.name);
        self.select
            .extras
            .push((extra.name.to_owned(), Some(value.into_expr())));
        self
    }

    /// The rows of this query and of `other`, each once (`UNION`).
    ///
    /// Two queries of the model that read its rows (`Query<Station>`) give
    /// a query on the model like any other: it can be filtered, ordered,
    /// counted and paginated, and a row both have is given twice only if
    /// an extra value differs. Each branch keeps its own filters, order and
    /// limit.
    ///
    /// Two queries that select the same columns (a tuple, or a row's), of
    /// any models, give a [`Union`] of those rows, read as them.
    ///
    /// Anything else does not compile ([`Unite`]).
    pub fn union<O>(self, other: O) -> <Self as Unite<O>>::Output
    where
        Self: Unite<O>,
    {
        self.unite(other, false)
    }

    /// The same without removing anything (`UNION ALL`).
    pub fn union_all<O>(self, other: O) -> <Self as Unite<O>>::Output
    where
        Self: Unite<O>,
    {
        self.unite(other, true)
    }

    /// The union of these branches, whose extra values are the first's.
    fn of_parts(parts: Vec<Select>, all: bool) -> Self {
        let extras = parts
            .first()
            .map(|first| &first.extras[..])
            .unwrap_or_default()
            .iter()
            .map(|(name, _)| (name.clone(), None))
            .collect();
        Query {
            select: Select {
                default_reads: M::COLUMN_READS,
                extras,
                ..Select::from_source(
                    Source::Union {
                        table: M::TABLE,
                        parts,
                        all,
                    },
                    M::COLUMNS,
                )
            },
            _m: PhantomData,
        }
    }

    /// Groups the rows by these values: the columns selected are then
    /// these values and aggregates (`func::avg`, `func::count`…) over each
    /// group.
    pub fn group_by(mut self, keys: impl SelectList) -> Self {
        self.select
            .group_by
            .extend(keys.into_items().into_iter().map(|item| item.expr));
        self
    }

    /// Keeps the groups that match a condition on their aggregates
    /// (successive calls combine with `AND`).
    pub fn having(mut self, cond: Cond) -> Self {
        self.select.having.push(cond);
        self
    }

    /// Orders the rows, after the order given before (`then by`).
    pub fn order_by(mut self, order: impl IntoIterator<Item = OrderItem>) -> Self {
        self.select.order.extend(order);
        self
    }

    /// The same with this ordering instead of the one it had.
    pub fn reorder(mut self, order: impl IntoIterator<Item = OrderItem>) -> Self {
        self.select.order.clear();
        self.select.order.extend(order);
        self
    }

    /// At most `n` rows.
    pub fn limit(mut self, n: u64) -> Self {
        self.select.limit = Some(n);
        self
    }

    /// The scan of a vector index for this read (pgvector's settings, set
    /// for it alone): `.vector_scan(VectorScan::hnsw().ef_search(100))`.
    /// See [`VectorScan`](crate::vector::VectorScan).
    pub fn vector_scan<S: crate::vector::ScanSettings>(mut self, scan: S) -> Self {
        self.select.settings.extend(scan.settings());
        self
    }

    /// The rows after the first `n`.
    pub fn offset(mut self, n: u64) -> Self {
        self.select.offset = Some(n);
        self
    }

    /// Declares a CTE usable in this query.
    pub fn with<R>(mut self, cte: &Cte<R>) -> Self {
        self.select.ctes.push(cte.untyped());
        self
    }

    /// Inner join to a CTE.
    pub fn join_cte<R>(mut self, cte: &CteRef<R>, on: Cond) -> Self {
        self.select.joins.push(ExplicitJoin {
            table: cte.name.clone(),
            alias: cte.read_as().to_owned(),
            on,
        });
        self
    }

    /// `EXISTS (this query)`.
    pub fn exists(self) -> Cond {
        Cond::Exists(Box::new(self.select))
    }

    /// This query as a scalar sub-query giving `value`: one row, one column
    /// (an aggregate, usually: `func::max(..)`), usable wherever a value of
    /// that type is.
    pub fn scalar<T, N>(mut self, value: impl Into<Typed<T, N>>) -> Typed<T, crate::path::Null> {
        self.select.columns = vec![value.into().into()];
        Typed::new(Expr::Sub(Box::new(self.select)))
    }

    /// How many rows this query has, as a scalar sub-query: for a query
    /// correlated to the enclosing one with `.outer()`.
    pub fn scalar_count(&self) -> Typed<i64> {
        Typed::new(Expr::Sub(Box::new(self.count())))
    }

    /// The query as what rows are read from: a `Select`, or, after a
    /// `select` of columns, one that says their types ([`Selected`]).
    pub fn into_select(self) -> Out::Select
    where
        Out: Output,
    {
        Out::of(self.select)
    }

    /// The query without its types.
    pub fn as_select(&self) -> &Select {
        &self.select
    }

    /// Its `ORDER BY`, as it stands.
    pub fn ordering(&self) -> &[OrderItem] {
        &self.select.order
    }

    /// Its SQL for `dialect`, with its parameters.
    pub fn render(&self, dialect: &dyn Dialect) -> Result<Sql, Error> {
        self.select.render(dialect)
    }

    /// Renders the query for the default dialect.
    #[cfg(feature = "postgres")]
    pub fn to_sql(&self) -> Result<Sql, Error> {
        self.render(&crate::DefaultDialect::default())
    }
}

impl<M, Out> From<Query<M, Out>> for Select {
    fn from(q: Query<M, Out>) -> Select {
        q.select
    }
}
