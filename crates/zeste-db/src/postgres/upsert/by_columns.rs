//! The upserts by columns: Django's own algorithm, in a transaction. The
//! rows whose columns have the object's values are read (`FOR UPDATE`
//! for an update), by the key, two at most: none, the object is
//! inserted; one, it is answered, or written; two, [`Error::Multiple`].
//!
//! Two transactions creating the same row at once both create it, as
//! with Django without a unique: a unique of the model makes it safe.

use zeste_query::{Object, Query};

use super::super::Db;
use super::super::row::FromRow;
use super::{by_key, lookup, no_row};
use crate::Error;
use crate::hooks::{ModelHooks, atomic};

impl Db {
    /// `get_or_create` (`update` is `None`) or `update_or_create` (the
    /// columns written) by `columns`.
    pub(super) async fn by_columns<M>(
        &self,
        object: &M,
        columns: &[&'static str],
        update: Option<&[M::Column]>,
    ) -> Result<(M, bool), Error>
    where
        M: Object + FromRow + ModelHooks,
    {
        let mut query = Query::<M>::all()
            .filter(lookup(object, columns, None)?)
            .for_first()
            .limit(2);
        if update.is_some() {
            query = query.for_update();
        }
        atomic(self, true, async |db: &Db| {
            let mut found = db.all(&query).await?;
            if found.len() > 1 {
                return Err(Error::Multiple(format!(
                    "`{}` has several rows of ({}) as given",
                    M::TABLE,
                    columns.join(", ")
                )));
            }
            match (found.pop(), update) {
                (None, _) => {
                    let new: M = db.insert(&M::inserting(object.insert_of())).await?;
                    M::inserted(db, &new).await?;
                    Ok((new, true))
                }
                (Some(row), None) => Ok((row, false)),
                (Some(row), Some(columns)) => db.update_found(object, row, columns).await,
            }
        })
        .await
    }

    /// The row found, its `columns` written from `object` (and the
    /// behaviours' own), then read again; its hooks told.
    async fn update_found<M>(
        &self,
        object: &M,
        old: M,
        columns: &[M::Column],
    ) -> Result<(M, bool), Error>
    where
        M: Object + FromRow + ModelHooks,
    {
        let update = M::updating(object.update_of(columns));
        if update.is_empty() {
            return Ok((old, false));
        }
        let key = by_key(&old)?;
        self.execute(&update.filter(key.clone())).await?;
        let new = self
            .first(&Query::<M>::all().filter(key))
            .await?
            .ok_or_else(no_row::<M>)?;
        M::updated(self, Some(&old), &new).await?;
        Ok((new, false))
    }
}
