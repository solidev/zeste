//! Creating or updating one object: `get_or_create` and
//! `update_or_create`, Django's names, by a unique (`by_unique.rs`: an
//! `ON CONFLICT`, never a unique violation) or by columns (`by_columns.rs`:
//! Django's own `SELECT` then write, in a transaction).
//!
//! Both are writes of one object: the model's behaviours run (`Tracking`
//! stamps `created` on a row created, `updated` on a row created or
//! updated), and its hooks (`inserted` when created, `updated` when
//! updated, nothing when only found), in one transaction with the write.

use zeste_query::{By, ColumnOf, Cond, Expr, Object, Op, PathRef, Value};

use super::Db;
use super::row::FromRow;
use crate::Error;
use crate::hooks::ModelHooks;

mod by_columns;
mod by_unique;

impl Db {
    /// The row `object` stands for, found by `by`, or created from it:
    /// Django's `get_or_create`, answering `(row, created)`.
    ///
    /// `object` holds the values of the row created, every column
    /// (`..Default::default()` or a function of the model's defaults gives
    /// the rest); `by` is what the row is found by, its values the
    /// object's: a unique of the model (`StationUnique::Code`), or a slice
    /// of its columns (`&[StationColumn::City, StationColumn::Name]`).
    ///
    /// By a unique, nothing can create the row twice (`INSERT … ON
    /// CONFLICT DO NOTHING`, then the row read again if another
    /// transaction created it first). By columns, as Django: read, then
    /// created if it is not there, which two transactions at once may
    /// both do; more than one row found is [`Error::Multiple`]. A unique
    /// one of whose values is NULL is matched as columns (`IS NULL`): two
    /// NULLs are not a conflict.
    pub async fn get_or_create<M>(&self, object: &M, by: impl By<M>) -> Result<(M, bool), Error>
    where
        M: Object + FromRow + ModelHooks,
    {
        self.writes::<M>()?;
        match by_unique::target(object, by.matched()) {
            Ok(target) => self.get_by_unique(object, target).await,
            Err(columns) => self.by_columns(object, &columns, None).await,
        }
    }

    /// The row `object` stands for, found by `by` and its `columns`
    /// written from `object`, or created from it: Django's
    /// `update_or_create`, answering `(row, created)`.
    ///
    /// `columns` are Django's `defaults`: what is written when the row is
    /// there (and the model's behaviours' own, `updated`); the row
    /// created has every column of `object` (Django's `create_defaults`
    /// are the others). By a unique, one statement (`INSERT … ON CONFLICT
    /// … DO UPDATE`); by columns, Django's `SELECT … FOR UPDATE` then the
    /// write, as [`Db::get_or_create`].
    pub async fn update_or_create<M, C>(
        &self,
        object: &M,
        by: impl By<M>,
        columns: &[C],
    ) -> Result<(M, bool), Error>
    where
        M: Object + FromRow + ModelHooks,
        C: ColumnOf<M>,
    {
        self.writes::<M>()?;
        let columns: Vec<M::Column> = columns.iter().map(|c| c.column()).collect();
        match by_unique::target(object, by.matched()) {
            Ok(target) => self.update_by_unique(object, target, &columns).await,
            Err(names) => self.by_columns(object, &names, Some(&columns)).await,
        }
    }
}

/// The condition the row matched has: each column equal to the object's
/// value (`IS NULL` for a NULL), and a partial index's condition.
fn lookup<M: Object>(
    object: &M,
    columns: &[&'static str],
    condition: Option<&'static str>,
) -> Result<Cond, Error> {
    let mut conds = Vec::new();
    for column in columns {
        let path = Expr::Col(PathRef {
            root: M::TABLE,
            hops: Vec::new(),
            col: column,
        });
        conds.push(match value(object, column)? {
            Expr::Lit(Value::Null) => Cond::IsNull(path, true),
            value => Cond::Cmp(path, Op::Eq, value),
        });
    }
    conds.extend(condition.map(|sql| Cond::Expr(Expr::Raw(sql))));
    Ok(Cond::And(conds))
}

/// The object's value of `column`: every column a match names is one the
/// object writes, or its key.
fn value<M: Object>(object: &M, column: &str) -> Result<Expr, Error> {
    object.value_of(column).ok_or_else(|| {
        Error::Query(zeste_query::Error::Unsupported(format!(
            "`{column}` is not a column a `{}` object writes",
            M::TABLE
        )))
    })
}

/// The row of this object's key.
fn by_key<M: Object>(object: &M) -> Result<Cond, Error> {
    lookup(object, &[M::PK], None)
}

/// An `INSERT … RETURNING` that gave no row where one was due.
fn no_row<M: Object>() -> Error {
    Error::NotFound(format!("the upsert into `{}` returned no row", M::TABLE))
}
