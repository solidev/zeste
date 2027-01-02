//! Statements of many rows, each column one parameter, an array of its
//! values: [`InsertMany`] (`INSERT … SELECT … FROM unnest(…)`) and
//! [`UpdateMany`] (`UPDATE … FROM unnest(…)`). What zeste-db's
//! `bulk_create` and `bulk_update` write: a statement has as many
//! parameters as columns, whatever the count of rows.
//!
//! They are built from the inserts and updates of single rows (the
//! model's behaviours applied), all of which give the same columns, in
//! the same order: zeste-db groups them first.

use std::marker::PhantomData;

use super::{Insert, OnConflict, Update};
use crate::dialect::Dialect;
use crate::error::Error;
use crate::expr::{Expr, PathRef};
use crate::meta::Schema;
use crate::render::{self, Sql};
use crate::value::Value;

/// One column of a statement of many rows: its values, one per row, and
/// its type (`Schema::COLUMN_DEFS`), which the array is cast to.
#[doc(hidden)]
#[derive(Debug, Clone)]
pub struct ArrayColumn {
    /// The column.
    pub name: &'static str,
    /// Its type, as the model declares it (`character varying(40)[]`).
    pub sql_type: &'static str,
    /// Its value in each row.
    pub values: Vec<Value>,
}

/// An `INSERT` of many rows of `M`, returning them as stored, in order.
#[doc(hidden)]
#[derive(Debug)]
pub struct InsertMany<M> {
    columns: Vec<ArrayColumn>,
    conflict: Option<OnConflict>,
    _m: PhantomData<fn() -> M>,
}

impl<M: Schema> InsertMany<M> {
    /// The rows of `inserts`, which give the same columns in one order.
    pub fn new(inserts: &[Insert<M>]) -> Result<Self, Error> {
        let rows = inserts.iter().map(|insert| insert.values());
        Ok(InsertMany {
            columns: arrays::<M>(rows)?,
            conflict: None,
            _m: PhantomData,
        })
    }

    /// The same, doing `conflict` when a row breaks a unique.
    pub fn on_conflict(mut self, conflict: OnConflict) -> Self {
        self.conflict = Some(conflict);
        self
    }

    /// Its SQL, `RETURNING` the model's columns.
    pub fn render(&self, dialect: &dyn Dialect) -> Result<Sql, Error> {
        render::render_insert_many(
            M::TABLE,
            &self.columns,
            self.conflict.as_ref(),
            M::COLUMNS,
            dialect,
        )
    }

    /// Its SQL without `RETURNING`: only the count of its rows is asked.
    pub fn render_counted(&self, dialect: &dyn Dialect) -> Result<Sql, Error> {
        render::render_insert_many(
            M::TABLE,
            &self.columns,
            self.conflict.as_ref(),
            &[],
            dialect,
        )
    }
}

/// An `UPDATE` of many rows of `M`, each by its key.
#[doc(hidden)]
#[derive(Debug)]
pub struct UpdateMany<M> {
    key: ArrayColumn,
    columns: Vec<ArrayColumn>,
    _m: PhantomData<fn() -> M>,
}

impl<M: Schema> UpdateMany<M> {
    /// The rows of these keys, each updated as `updates` (which set the
    /// same columns in one order) say.
    pub fn new(keys: Vec<Value>, updates: Vec<Update<M>>) -> Result<Self, Error> {
        let sets: Vec<Vec<(PathRef, Expr)>> = updates.into_iter().map(Update::into_sets).collect();
        Ok(UpdateMany {
            key: ArrayColumn {
                name: M::PK,
                sql_type: sql_type::<M>(M::PK)?,
                values: keys,
            },
            columns: arrays::<M>(sets.iter().map(Vec::as_slice))?,
            _m: PhantomData,
        })
    }

    /// Its SQL.
    pub fn render(&self, dialect: &dyn Dialect) -> Result<Sql, Error> {
        render::render_update_many(M::TABLE, &self.key, &self.columns, dialect)
    }
}

/// The columns of these rows, each an array of literals.
fn arrays<'a, M: Schema>(
    rows: impl Iterator<Item = &'a [(PathRef, Expr)]>,
) -> Result<Vec<ArrayColumn>, Error> {
    let mut columns: Vec<ArrayColumn> = Vec::new();
    for (at, row) in rows.enumerate() {
        if at > 0 && row.len() != columns.len() {
            return Err(apart::<M>());
        }
        for (i, (column, value)) in row.iter().enumerate() {
            let Expr::Lit(value) = value else {
                return Err(Error::Unsupported(format!(
                    "a bulk write of `{}`: the value of `{}` must be a literal",
                    M::TABLE,
                    column.col
                )));
            };
            if at == 0 {
                let sql_type = sql_type::<M>(column.col)?;
                columns.push(ArrayColumn {
                    name: column.col,
                    sql_type,
                    values: Vec::new(),
                });
            } else if columns[i].name != column.col {
                return Err(apart::<M>());
            }
            columns[i].values.push(value.clone());
        }
    }
    Ok(columns)
}

/// The type the model declares for `column`.
fn sql_type<M: Schema>(column: &str) -> Result<&'static str, Error> {
    M::COLUMN_DEFS
        .iter()
        .find(|c| c.name == column)
        .map(|c| c.sql_type)
        .ok_or_else(|| Error::Unsupported(format!("`{column}` is not a column of `{}`", M::TABLE)))
}

fn apart<M: Schema>() -> Error {
    Error::Unsupported(format!(
        "a bulk write of `{}`: its rows do not give the same columns",
        M::TABLE
    ))
}

/// About how many bytes `value` takes as a parameter: what cuts the
/// batches of a bulk write.
#[doc(hidden)]
pub fn size_of(value: &Value) -> usize {
    match value {
        Value::Null | Value::Bool(_) => 1,
        Value::Text(text) => text.len() + 4,
        Value::Binary(bytes) => bytes.len() + 4,
        Value::Json(json) => json.to_string().len() + 4,
        Value::TextArray(texts) => texts.iter().map(|t| t.len() + 4).sum::<usize>() + 20,
        Value::IntArray(ints) => ints.len() * 12 + 20,
        Value::Array(items) => items.iter().map(size_of).sum::<usize>() + 20,
        _ => 16,
    }
}
