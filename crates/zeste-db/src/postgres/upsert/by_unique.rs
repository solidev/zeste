//! The upserts by a unique: `INSERT … ON CONFLICT`, which never raises a
//! unique violation, so that two transactions creating one row at once
//! both answer it.
//!
//! `update_or_create` is one statement; whether its row was created is
//! read from it (`xmax = 0`: a row inserted has no `xmax`, the version an
//! `ON CONFLICT DO UPDATE` writes carries its lock's: PostgreSQL's
//! implementation since 9.5, `RETURNING old` in 18). `get_or_create`
//! reads first, then inserts `ON CONFLICT DO NOTHING`, then reads again
//! if another transaction created the row in between.

use zeste_query::dialect::Postgres;
use zeste_query::query::{OnConflict, Target};
use zeste_query::{Match, Object, Query};

use super::super::observe::Kind;
use super::super::row::{FromRow, get};
use super::super::{Db, Info};
use super::{lookup, no_row, value};
use crate::Error;
use crate::hooks::{ModelHooks, atomic};

/// The `ON CONFLICT` target of a match by a unique; the columns to match
/// by, Django's way, for a match by columns, or by a unique one of whose
/// values is NULL (two NULLs are not a conflict, but `nulls_not_distinct`).
pub(super) fn target<M: Object>(object: &M, matched: Match) -> Result<Target, Vec<&'static str>> {
    let nulls_equal = matches!(
        matched,
        Match::Unique {
            nulls_equal: true,
            ..
        }
    );
    let columns = matched.columns();
    let has_null = columns.iter().any(|c| {
        matches!(
            value(object, c),
            Ok(zeste_query::Expr::Lit(zeste_query::Value::Null))
        )
    });
    match Target::of(&matched) {
        Some(target) if nulls_equal || !has_null => Ok(target),
        _ => Err(columns),
    }
}

impl Db {
    /// `get_or_create` by a unique: read, else insert `DO NOTHING`, else
    /// read again.
    pub(super) async fn get_by_unique<M>(
        &self,
        object: &M,
        target: Target,
    ) -> Result<(M, bool), Error>
    where
        M: Object + FromRow + ModelHooks,
    {
        let query = Query::<M>::all().filter(lookup(object, &target.columns, target.condition)?);
        if let Some(row) = self.first(&query).await? {
            return Ok((row, false));
        }
        atomic(self, M::ANY, async |db: &Db| {
            let insert = M::inserting(object.insert_of())
                .with_made_key(db.uuid_keys())
                .on_conflict(OnConflict::Nothing(Some(target.clone())));
            let rows = db
                .run(&insert.render(&Postgres)?, Info::of::<M>(Kind::Insert))
                .await?;
            if let Some(row) = rows.first() {
                let new = M::from_row(row, 0)?;
                M::inserted(db, &new).await?;
                return Ok((new, true));
            }
            // Created by another transaction since the first reading.
            let row = db.first(&query).await?.ok_or_else(no_row::<M>)?;
            Ok((row, false))
        })
        .await
    }

    /// `update_or_create` by a unique: one `INSERT … ON CONFLICT … DO
    /// UPDATE`, the row before it read first (`FOR UPDATE`) when a hook
    /// asks for it. Nothing to write (no column, no behaviour's): as
    /// `get_or_create`.
    pub(super) async fn update_by_unique<M>(
        &self,
        object: &M,
        target: Target,
        columns: &[M::Column],
    ) -> Result<(M, bool), Error>
    where
        M: Object + FromRow + ModelHooks,
    {
        let update = M::updating(object.update_of(columns));
        if update.is_empty() {
            return self.get_by_unique(object, target).await;
        }
        let found = lookup(object, &target.columns, target.condition)?;
        atomic(self, M::ANY, async |db: &Db| {
            let old = match M::OLD {
                true => {
                    db.first(&Query::<M>::all().filter(found.clone()).for_update())
                        .await?
                }
                false => None,
            };
            let insert = M::inserting(object.insert_of())
                .with_made_key(db.uuid_keys())
                .on_conflict(OnConflict::update(target.clone(), update));
            let rows = db
                .run(
                    &insert.render_upsert(&Postgres)?,
                    Info::of::<M>(Kind::Insert),
                )
                .await?;
            let row = rows.first().ok_or_else(no_row::<M>)?;
            let (created, new): (bool, M) = (get(row, 0)?, M::from_row(row, 1)?);
            match created {
                true => M::inserted(db, &new).await?,
                false => M::updated(db, old.as_ref(), &new).await?,
            }
            Ok((new, created))
        })
        .await
    }
}
