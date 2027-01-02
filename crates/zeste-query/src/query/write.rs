//! The writes of a model: [`Update`], [`Insert`] and [`Delete`], built
//! like a query and rendered by the dialect.
//!
//! A write's conditions name the model's own columns; one through a
//! relation is turned into a condition on the key (`by_key`), since an
//! `UPDATE` or a `DELETE` cannot join.

use std::marker::PhantomData;

use super::{OnConflict, Query};
use crate::dialect::Dialect;
use crate::error::Error;
use crate::expr::{Cond, Expr, PathRef};
use crate::json::IntoColumn;
use crate::meta::Model;
use crate::path::{Operand, SelectItem};
use crate::render::{self, Sql};
use crate::value::Value;

/// The same rows, asked by their keys: `pk IN (SELECT pk FROM … WHERE
/// filters)`. What an update or a delete whose filter follows a relation
/// is written as: the sub-query may join, the statement itself may not.
fn by_key<M: Model>(filters: &[Cond]) -> Vec<Cond> {
    let key = Expr::Col(PathRef {
        root: M::TABLE,
        hops: Vec::new(),
        col: M::PK,
    });
    let mut rows = Query::<M>::all().select;
    rows.filters = filters.to_vec();
    rows.columns = vec![SelectItem {
        expr: key.clone(),
        alias: None,
    }];
    vec![Cond::InSub(key, Box::new(rows))]
}

/// An `UPDATE` of the rows of `M` matched by its filters.
#[derive(Debug)]
pub struct Update<M> {
    sets: Vec<(PathRef, Expr)>,
    filters: Vec<Cond>,
    _m: PhantomData<fn() -> M>,
}

// By hand: `derive(Clone)` would require `M: Clone`.
impl<M> Clone for Update<M> {
    fn clone(&self) -> Self {
        Update {
            sets: self.sets.clone(),
            filters: self.filters.clone(),
            _m: PhantomData,
        }
    }
}

impl<M: Model> Default for Update<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<M: Model> Update<M> {
    /// An update of no column and no condition yet. It is refused without
    /// a filter: every row is said so, `.filter(Cond::Const(true))`.
    pub fn new() -> Self {
        Update {
            sets: Vec::new(),
            filters: Vec::new(),
            _m: PhantomData,
        }
    }

    /// Sets a column of `M` to a value or expression of the same type.
    pub fn set<T, N>(mut self, column: impl IntoColumn<T, N>, value: impl Operand<T>) -> Self {
        let column = column.into_column().into_path_ref();
        // Set twice, a column keeps its last value.
        self.sets.retain(|(c, _)| c.col != column.col);
        self.sets.push((column, value.into_expr()));
        self
    }

    /// Sets the column named `column` to an expression built by hand:
    /// what zeste's own behaviours write (a translation's status). Not
    /// checked against the column's type.
    #[doc(hidden)]
    pub fn set_expr(mut self, column: &'static str, value: Expr) -> Self {
        let column = crate::path::Prefix::root::<M>()
            .col::<()>(column)
            .into_path_ref();
        self.sets.retain(|(c, _)| c.col != column.col);
        self.sets.push((column, value));
        self
    }

    /// Has no column been set? Such an update has nothing to run.
    /// Does it set `column`?
    pub fn sets(&self, column: &str) -> bool {
        self.sets.iter().any(|(c, _)| c.col == column)
    }

    /// The same update, without what it set `column` to: a column the
    /// application keeps for itself (`created`).
    pub fn without(mut self, column: &str) -> Self {
        self.sets.retain(|(c, _)| c.col != column);
        self
    }

    /// The value it sets `column` to, when it is a value (not an
    /// expression).
    pub fn literal(&self, column: &str) -> Option<&Value> {
        self.sets.iter().find_map(|(c, e)| match e {
            Expr::Lit(value) if c.col == column => Some(value),
            _ => None,
        })
    }

    /// It sets no column: there is nothing to run.
    pub fn is_empty(&self) -> bool {
        self.sets.is_empty()
    }

    /// What it sets, without its filters.
    pub(crate) fn into_sets(self) -> Vec<(PathRef, Expr)> {
        self.sets
    }

    /// The values it sets, column by column.
    pub fn values(&self) -> &[(PathRef, Expr)] {
        &self.sets
    }

    /// The names of the columns it sets, in order.
    pub fn columns(&self) -> Vec<&'static str> {
        self.sets.iter().map(|(c, _)| c.col).collect()
    }

    /// Which rows to update. Required: an update without filter is refused.
    pub fn filter(mut self, cond: Cond) -> Self {
        self.filters.push(cond);
        self
    }

    /// A filter that follows a relation (`Journey::origin().city().eq(..)`)
    /// is asked by the rows' keys: `id IN (SELECT id … JOIN … WHERE …)`.
    pub fn render(&self, dialect: &dyn Dialect) -> Result<Sql, Error> {
        match render::render_update(M::TABLE, &self.sets, &self.filters, dialect)? {
            render::Written::Sql(sql) => Ok(sql),
            render::Written::Joins(_) => {
                let filters = by_key::<M>(&self.filters);
                match render::render_update(M::TABLE, &self.sets, &filters, dialect)? {
                    render::Written::Sql(sql) => Ok(sql),
                    render::Written::Joins(why) => Err(Error::Unsupported(why)),
                }
            }
        }
    }

    /// Renders the update for the default dialect.
    #[cfg(feature = "postgres")]
    pub fn to_sql(&self) -> Result<Sql, Error> {
        self.render(&crate::DefaultDialect::default())
    }
}

/// An `INSERT` of one row of `M`, returning the row as stored.
#[derive(Debug)]
pub struct Insert<M> {
    values: Vec<(PathRef, Expr)>,
    conflict: Option<OnConflict>,
    _m: PhantomData<fn() -> M>,
}

// By hand: `derive(Clone)` would require `M: Clone`.
impl<M> Clone for Insert<M> {
    fn clone(&self) -> Self {
        Insert {
            values: self.values.clone(),
            conflict: self.conflict.clone(),
            _m: PhantomData,
        }
    }
}

impl<M: Model> Default for Insert<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<M: Model> Insert<M> {
    /// An insert of no value yet: the columns given take theirs, the others
    /// their defaults.
    pub fn new() -> Self {
        Insert {
            values: Vec::new(),
            conflict: None,
            _m: PhantomData,
        }
    }

    /// Gives a column its value. A column that is not given takes its
    /// database default.
    pub fn value<T, N>(mut self, column: impl IntoColumn<T, N>, value: impl Operand<T>) -> Self {
        let column = column.into_column().into_path_ref();
        // Given twice, a column keeps its last value.
        self.values.retain(|(c, _)| c.col != column.col);
        self.values.push((column, value.into_expr()));
        self
    }

    /// Does it give `column` a value?
    pub fn sets(&self, column: &str) -> bool {
        self.values.iter().any(|(c, _)| c.col == column)
    }

    /// The same insert, with the key zeste makes when the model's key is a
    /// uuid that the insert does not give and that zeste makes (`by`): a
    /// version 7, ordered by time.
    pub fn with_made_key(mut self, by: crate::UuidKeys) -> Self {
        if M::KEY_KIND == crate::KeyKind::Uuid && by == crate::UuidKeys::Zeste && !self.sets(M::PK)
        {
            self.values.push((
                PathRef {
                    root: M::TABLE,
                    hops: Vec::new(),
                    col: M::PK,
                },
                Expr::Lit(Value::Uuid(uuid::Uuid::now_v7())),
            ));
        }
        self
    }

    /// The same insert, giving its row this key, whoever makes the keys:
    /// what zeste-db's `bulk_restore` writes.
    #[doc(hidden)]
    pub fn with_key(mut self, key: Value) -> Self {
        self.values.retain(|(c, _)| c.col != M::PK);
        let column = PathRef {
            root: M::TABLE,
            hops: Vec::new(),
            col: M::PK,
        };
        self.values.insert(0, (column, Expr::Lit(key)));
        self
    }

    /// The value it gives `column`, when it is a value (not an expression).
    pub fn literal(&self, column: &str) -> Option<&Value> {
        self.values.iter().find_map(|(c, e)| match e {
            Expr::Lit(value) if c.col == column => Some(value),
            _ => None,
        })
    }

    /// The values it gives, column by column.
    pub fn values(&self) -> &[(PathRef, Expr)] {
        &self.values
    }

    /// The same insert, doing `conflict` when its row breaks a unique:
    /// what zeste-db's upserts write.
    #[doc(hidden)]
    pub fn on_conflict(mut self, conflict: OnConflict) -> Self {
        self.conflict = Some(conflict);
        self
    }

    /// Its SQL (`INSERT … RETURNING` the model's columns).
    pub fn render(&self, dialect: &dyn Dialect) -> Result<Sql, Error> {
        self.rendered(M::COLUMNS, false, dialect)
    }

    /// Like [`Insert::render`], with the primary key as an extra first
    /// returned column: for callers that need the key of the new row.
    pub fn render_keyed(&self, dialect: &dyn Dialect) -> Result<Sql, Error> {
        let mut returning = vec![M::PK];
        returning.extend(M::COLUMNS);
        self.rendered(&returning, false, dialect)
    }

    /// Like [`Insert::render`], whether the row was created before the
    /// model's columns (`xmax = 0`, false for a row an `ON CONFLICT DO
    /// UPDATE` wrote).
    #[doc(hidden)]
    pub fn render_upsert(&self, dialect: &dyn Dialect) -> Result<Sql, Error> {
        self.rendered(M::COLUMNS, true, dialect)
    }

    fn rendered(
        &self,
        returning: &[&'static str],
        created: bool,
        dialect: &dyn Dialect,
    ) -> Result<Sql, Error> {
        let returned = render::Returned {
            columns: returning,
            created,
        };
        render::render_insert(
            M::TABLE,
            &self.values,
            self.conflict.as_ref(),
            returned,
            dialect,
        )
    }

    /// Renders the insert for the default dialect.
    #[cfg(feature = "postgres")]
    pub fn to_sql(&self) -> Result<Sql, Error> {
        self.render(&crate::DefaultDialect::default())
    }
}

/// A `DELETE` of the rows of `M` matched by its filters.
#[derive(Debug)]
pub struct Delete<M> {
    filters: Vec<Cond>,
    _m: PhantomData<fn() -> M>,
}

impl<M: Model> Default for Delete<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<M: Model> Delete<M> {
    /// A deletion with no condition yet. It is refused without a filter:
    /// every row is said so, `.filter(Cond::Const(true))`.
    pub fn new() -> Self {
        Delete {
            filters: Vec::new(),
            _m: PhantomData,
        }
    }

    /// Which rows to delete. Required: a delete without filter is refused.
    pub fn filter(mut self, cond: Cond) -> Self {
        self.filters.push(cond);
        self
    }

    /// A filter that follows a relation is asked by the rows' keys, as an
    /// update's.
    pub fn render(&self, dialect: &dyn Dialect) -> Result<Sql, Error> {
        match render::render_delete(M::TABLE, &self.filters, dialect)? {
            render::Written::Sql(sql) => Ok(sql),
            render::Written::Joins(_) => {
                let filters = by_key::<M>(&self.filters);
                match render::render_delete(M::TABLE, &filters, dialect)? {
                    render::Written::Sql(sql) => Ok(sql),
                    render::Written::Joins(why) => Err(Error::Unsupported(why)),
                }
            }
        }
    }

    /// Renders the delete for the default dialect.
    #[cfg(feature = "postgres")]
    pub fn to_sql(&self) -> Result<Sql, Error> {
        self.render(&crate::DefaultDialect::default())
    }
}
