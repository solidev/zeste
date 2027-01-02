//! Bulk writes: `bulk_create`, `bulk_create_with` and `bulk_update`,
//! Django's names; `bulk_restore`, the rows as they are (`restore.rs`). Each statement sends a column as one parameter, an
//! array of its values (`unnest`, zeste-query's `InsertMany` and
//! `UpdateMany`): no limit of parameters, whatever the count of rows.
//!
//! The model's behaviours run for every row (`Tracking` stamps them);
//! its hooks do not, as for a statement (`db.execute(&Update…)`): they
//! are about an object. The rows are cut into batches (`batches.rs`), all
//! run in one transaction: all or nothing.

use std::collections::HashSet;

use zeste_query::dialect::Postgres;
use zeste_query::object::ArrayTexts;
use zeste_query::query::{InsertMany, OnConflict, Set, UpdateMany};
use zeste_query::{ColumnOf, Conflicts, Expr, Insert, Object, Schema, Update, Value};

use super::observe::Kind;
use super::row::FromRow;
use super::{Db, Info};
use crate::Error;
use crate::hooks::atomic;

mod batches;
mod restore;

use batches::statements;

impl Db {
    /// Inserts these objects, in as few statements as their size allows;
    /// answers the rows as stored, keys and defaults included, in the
    /// order given: Django's `bulk_create`. A row that breaks a unique
    /// fails the whole: nothing is written. A key the database gives (an
    /// identity) is never sent, whatever the object holds:
    /// [`Db::bulk_restore`] writes rows with theirs.
    pub async fn bulk_create<M>(&self, objects: &[M]) -> Result<Vec<M>, Error>
    where
        M: Object + Schema + FromRow,
        M::Arrays: ArrayTexts,
    {
        self.bulk_create_with(objects, Conflicts::fail()).await
    }

    /// [`Db::bulk_create`], a row that breaks a unique ignored
    /// (`Conflicts::ignore()`: only the rows inserted are answered) or
    /// updating the row it meets (`Conflicts::update(unique, &[columns])`:
    /// every row answered). Two objects of one target's values are
    /// refused before anything is sent: PostgreSQL would refuse the second.
    pub async fn bulk_create_with<M>(
        &self,
        objects: &[M],
        conflicts: Conflicts<M>,
    ) -> Result<Vec<M>, Error>
    where
        M: Object + Schema + FromRow,
        M::Arrays: ArrayTexts,
    {
        self.writes::<M>()?;
        if objects.is_empty() {
            return Ok(Vec::new());
        }
        let uuid_keys = self.uuid_keys();
        let inserts: Vec<Insert<M>> = objects
            .iter()
            .map(|o| M::inserting(o.insert_of()).with_made_key(uuid_keys))
            .collect();
        let conflict = on_conflict(objects, &conflicts)?;
        let statements = statements(inserts.iter().map(Insert::values));
        atomic(self, statements.len() > 1, async |db: &Db| {
            let mut placed = Vec::with_capacity(objects.len());
            for batch in &statements {
                let chosen: Vec<Insert<M>> = batch.iter().map(|&i| inserts[i].clone()).collect();
                let mut many = InsertMany::<M>::new(&chosen)?;
                if let (Some(conflict), Some(first)) = (&conflict, chosen.first()) {
                    many = many.on_conflict(with_columns(conflict, first));
                }
                let sql = many.render(&Postgres)?;
                let rows = db.run(&sql, Info::of::<M>(Kind::Insert)).await?;
                let rows = rows
                    .iter()
                    .map(|row| M::from_row(row, 0))
                    .collect::<Result<_, _>>()?;
                place(&mut placed, batch, rows, conflicts.ignores());
            }
            placed.sort_by_key(|(rank, _)| *rank);
            Ok(placed.into_iter().map(|(_, row)| row).collect())
        })
        .await
    }

    /// Writes these columns of these objects (and the behaviours' own:
    /// `updated`), each row by its key; answers how many rows changed:
    /// Django's `bulk_update`. Two objects of one key are refused.
    pub async fn bulk_update<M, C>(&self, objects: &[M], columns: &[C]) -> Result<u64, Error>
    where
        M: Object + Schema,
        M::Arrays: ArrayTexts,
        C: ColumnOf<M>,
    {
        self.writes::<M>()?;
        let columns: Vec<M::Column> = columns.iter().map(|c| c.column()).collect();
        let updates: Vec<Update<M>> = objects
            .iter()
            .map(|o| M::updating(o.update_of(&columns)))
            .collect();
        let keys = objects
            .iter()
            .map(|o| literal::<M>(o.value_of(M::PK)))
            .collect::<Result<Vec<Value>, Error>>()?;
        unique_values::<M>(keys.iter().map(|k| vec![k.clone()]), M::PK)?;
        let statements = statements(updates.iter().map(Update::values));
        atomic(self, statements.len() > 1, async |db: &Db| {
            let mut changed = 0;
            for batch in &statements {
                let keys = batch.iter().map(|&i| keys[i].clone()).collect();
                let updates = batch.iter().map(|&i| updates[i].clone()).collect();
                let sql = UpdateMany::<M>::new(keys, updates)?.render(&Postgres)?;
                changed += db
                    .execute_info(&sql.text, &sql.params, Info::of::<M>(Kind::Update))
                    .await?;
            }
            Ok(changed)
        })
        .await
    }
}

/// The `ON CONFLICT` of `conflicts`, its target's values checked unique
/// among the objects.
fn on_conflict<M: Object>(
    objects: &[M],
    conflicts: &Conflicts<M>,
) -> Result<Option<OnConflict>, Error> {
    let Some((target, columns)) = conflicts.update_target() else {
        return Ok(conflicts.ignores().then_some(OnConflict::Nothing(None)));
    };
    let values = objects.iter().map(|o| {
        target
            .columns
            .iter()
            .map(|c| literal::<M>(o.value_of(c)))
            .collect::<Result<Vec<_>, _>>()
    });
    unique_values::<M>(
        values.collect::<Result<Vec<_>, _>>()?.into_iter(),
        &target.columns.join(", "),
    )?;
    let set = M::updating(objects[0].update_of(columns)).columns();
    Ok(Some(OnConflict::Update(
        target.clone(),
        set.into_iter().map(Set::Excluded).collect(),
    )))
}

/// The conflict of a statement, its update's columns those its rows give.
fn with_columns<M: Object>(conflict: &OnConflict, row: &Insert<M>) -> OnConflict {
    match conflict {
        OnConflict::Update(target, sets) => {
            let given = |name: &str| row.values().iter().any(|(c, _)| c.col == name);
            let sets = sets
                .iter()
                .filter(|s| matches!(s, Set::Excluded(name) if given(name)))
                .cloned()
                .collect();
            OnConflict::Update(target.clone(), sets)
        }
        other => other.clone(),
    }
}

/// The value of a column, a literal.
fn literal<M: Object>(value: Option<Expr>) -> Result<Value, Error> {
    match value {
        Some(Expr::Lit(value)) => Ok(value),
        _ => Err(Error::Query(zeste_query::Error::Unsupported(format!(
            "a bulk write of `{}` needs the values of its key and targets",
            M::TABLE
        )))),
    }
}

/// No two rows of the same values of `what`.
fn unique_values<M: Object>(
    values: impl Iterator<Item = Vec<Value>>,
    what: &str,
) -> Result<(), Error> {
    let mut seen = HashSet::new();
    for row in values {
        let text = format!("{row:?}");
        if !seen.insert(text.clone()) {
            return Err(Error::Query(zeste_query::Error::Unsupported(format!(
                "a bulk write of `{}` has two rows of ({what}) {text}: PostgreSQL would refuse \
                 the second",
                M::TABLE
            ))));
        }
    }
    Ok(())
}

/// The rows answered, in the order given: the `n`th row of a statement
/// is its `n`th object's (`RETURNING` follows `ORDER BY`); with conflicts
/// ignored, only the rows inserted, statement after statement.
fn place<M>(placed: &mut Vec<(usize, M)>, batch: &[usize], rows: Vec<M>, ignored: bool) {
    for (n, row) in rows.into_iter().enumerate() {
        let rank = match (ignored, batch.get(n)) {
            (false, Some(&at)) => at,
            _ => placed.len(),
        };
        placed.push((rank, row));
    }
}
