//! Reading: the rows of a query as models, partial models, tuples, a count
//! or an estimate; `first` and `last` here, `latest` and `earliest` in
//! `read/latest.rs`, a large read in chunks in `read/chunks.rs`, or as it
//! comes in `read/stream.rs`.
//!
//! Each method renders its query with the PostgreSQL dialect and runs it
//! through `run` (in `postgres.rs`), which reports it to the observers; the
//! rows are then read by [`FromRow`] or [`FromPartialRow`].

use zeste_query::dialect::Postgres;
use zeste_query::{Model, Query, Sql, Value};

use super::observe::Kind;
use super::partial::Partial;
use super::row::{FromPartialRow, FromRow, Reads, Row, reader};
use super::{Db, Info};
use crate::Error;

mod chunks;
mod latest;
mod stream;

pub use chunks::Chunks;
pub use stream::{Batches, Rows};

impl Db {
    /// Reads the rows of a hand-written query with parameters (`$1`, …).
    pub async fn query_sql<R: FromRow>(
        &self,
        sql: &str,
        params: &[Value],
    ) -> Result<Vec<R>, Error> {
        let sql = Sql {
            text: sql.to_owned(),
            params: params.to_vec(),
            settings: Vec::new(),
        };
        let rows = self.run(&sql, Info::RAW).await?;
        rows.iter().map(|row| R::from_row(row, 0)).collect()
    }

    /// Reads the rows of any query as `R` values (often a tuple, when the
    /// query picks its columns).
    ///
    /// A query that selected columns or a tuple of them says what its
    /// rows are, and `R` must read them: as many elements, each a `T` or
    /// an `Option<T>` for a column of type `T`. A wrong tuple does not
    /// compile. A `Select` built otherwise is read as whatever is asked.
    ///
    /// A model and values computed beside it: [`Query::also`], whose rows
    /// are `(M, value)`.
    pub async fn rows<R>(
        &self,
        select: &impl zeste_query::Readable<R, Shape: Reads<R>>,
    ) -> Result<Vec<R>, Error> {
        let rows = self.query(select.as_select()).await?;
        rows.iter().map(reader(select)).collect()
    }

    /// Reads the models of a query that keeps its default columns.
    pub async fn all<M: Model + FromRow>(&self, query: &Query<M>) -> Result<Vec<M>, Error> {
        self.reads::<M>()?;
        let rows = self
            .select(query.as_select(), Info::of::<M>(Kind::Select))
            .await?;
        rows.iter().map(|row| M::from_row(row, 0)).collect()
    }

    /// Reads the models of a query with only these columns filled:
    ///
    /// ```ignore
    /// # // from: examples/queries/src/reading.rs#partial
    /// let light = db
    ///     .all_partial(&query, (Station::id(), Station::name()))
    ///     .await?;
    /// ```
    ///
    /// The columns are the model's own, by their paths: a name misspelt
    /// does not compile, and a path through a relation is refused. What
    /// comes back is a [`Partial`], which reads as the model and cannot
    /// be saved as one.
    ///
    /// The primary key is always read, asked for or not: a model whose
    /// key is its type's default (`0`) would name another row, or none.
    pub async fn all_partial<M: Model + FromPartialRow, L: zeste_query::SelectList>(
        &self,
        query: &Query<M>,
        columns: L,
    ) -> Result<Vec<Partial<M>>, Error> {
        let mut names = Vec::new();
        for item in columns.into_items() {
            match item.expr {
                zeste_query::Expr::Col(path) if path.hops.is_empty() && path.root == M::TABLE => {
                    names.push(path.col)
                }
                zeste_query::Expr::Col(path) => {
                    return Err(Error::Query(zeste_query::Error::Unsupported(format!(
                        "a partial `{}` reads its own columns: `{}` is another table's",
                        M::TABLE,
                        path.dotted()
                    ))));
                }
                _ => {
                    return Err(Error::Query(zeste_query::Error::Unsupported(format!(
                        "a partial `{}` reads its columns, not what is computed from them",
                        M::TABLE
                    ))));
                }
            }
        }
        self.all_partial_named(query, &names).await
    }

    /// [`Db::all_partial`], the columns by their names: for what builds
    /// the list from a derive (the resources, from a serializer's fields).
    #[doc(hidden)]
    pub async fn all_partial_named<M: Model + FromPartialRow>(
        &self,
        query: &Query<M>,
        columns: &[&'static str],
    ) -> Result<Vec<Partial<M>>, Error> {
        self.reads::<M>()?;
        let with_key: Vec<&'static str>;
        let columns = match columns.contains(&M::PK) {
            true => columns,
            false => {
                with_key = std::iter::once(M::PK)
                    .chain(columns.iter().copied())
                    .collect();
                &with_key
            }
        };
        let rows = self
            .select(&query.only(columns), Info::of::<M>(Kind::Select))
            .await?;
        rows.iter()
            .map(|row| {
                Ok(Partial::new_unchecked(
                    M::from_partial_row(row, 0, columns)?,
                    columns,
                ))
            })
            .collect()
    }

    /// The first row, if there is one: in the query's order, or by the
    /// key when it has none (Django's `first()`), so that the same query
    /// always answers the same row.
    pub async fn first<M: Model + FromRow>(&self, query: &Query<M>) -> Result<Option<M>, Error> {
        let mut rows = self.all(&query.clone().for_first()).await?;
        Ok(rows.pop())
    }

    /// The last row, if there is one: the query's order reversed (each
    /// term the other way, `NULLS FIRST` or `LAST` when said), or by the
    /// key descending when it has none (Django's `last()`).
    pub async fn last<M: Model + FromRow>(&self, query: &Query<M>) -> Result<Option<M>, Error> {
        let mut rows = self.all(&query.clone().for_last()).await?;
        Ok(rows.pop())
    }

    /// Row count of the query, without its ordering or pagination.
    pub async fn count<M: Model, Out>(&self, query: &Query<M, Out>) -> Result<i64, Error> {
        self.reads::<M>()?;
        let rows = self
            .select(&query.count(), Info::of::<M>(Kind::Select))
            .await?;
        let rows: Vec<(i64,)> = rows
            .iter()
            .map(|row| <(i64,)>::from_row(row, 0))
            .collect::<Result<_, _>>()?;
        Ok(rows.first().map_or(0, |r| r.0))
    }

    /// PostgreSQL's estimate of the rows of the query, without its
    /// ordering or pagination: the `Plan Rows` of `EXPLAIN (FORMAT JSON)`,
    /// which reads no row. Close on a table whose statistics are fresh and
    /// a query of plain conditions; a guess on joins and expressions.
    pub async fn estimate<M: Model, Out>(&self, query: &Query<M, Out>) -> Result<i64, Error> {
        self.reads::<M>()?;
        let sql = query
            .as_select()
            .clone()
            .without_order()
            .render(&Postgres)?;
        let sql = Sql {
            text: format!("EXPLAIN (FORMAT JSON) {}", sql.text),
            params: sql.params,
            settings: sql.settings,
        };
        let rows = self.run(&sql, Info::of::<M>(Kind::Select)).await?;
        let plan: Option<serde_json::Value> = match rows.first() {
            Some(row) => Some(row.try_get(0)?),
            None => None,
        };
        Ok(plan
            .as_ref()
            .and_then(|plan| plan.pointer("/0/Plan/Plan Rows"))
            .and_then(serde_json::Value::as_f64)
            .map_or(0, |rows| rows.round() as i64))
    }

    /// The models of a query, only `columns` filled (every column when
    /// `None`), each with the row it was read from, whose values after the
    /// model's are `then`'s: what a cursor reads its position from.
    #[doc(hidden)]
    pub async fn all_then<M: Model + FromPartialRow>(
        &self,
        query: &Query<M>,
        columns: Option<&[&'static str]>,
        then: Vec<zeste_query::SelectItem>,
    ) -> Result<Vec<(M, Row)>, Error> {
        self.reads::<M>()?;
        let columns = columns.unwrap_or(M::COLUMNS);
        let with_key: Vec<&'static str>;
        let columns = match columns.contains(&M::PK) {
            true => columns,
            false => {
                with_key = std::iter::once(M::PK)
                    .chain(columns.iter().copied())
                    .collect();
                &with_key
            }
        };
        let rows = self
            .select(&query.only_then(columns, then), Info::of::<M>(Kind::Select))
            .await?;
        rows.into_iter()
            .map(|row| Ok((M::from_partial_row(&row, 0, columns)?, row)))
            .collect()
    }
}
