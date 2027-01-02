//! `bulk_restore`: many objects written as they are, their keys and their
//! dates included. What an import from another database, or a copy put
//! back, writes with.

use zeste_query::dialect::Postgres;
use zeste_query::object::ArrayTexts;
use zeste_query::query::{InsertMany, OnConflict, Set, Target};
use zeste_query::{Insert, Object, Schema, Value};

use super::batches::statements;
use super::{literal, unique_values};
use crate::Error;
use crate::hooks::atomic;
use crate::postgres::fixtures::identity_past;
use crate::postgres::observe::Kind;
use crate::postgres::{Db, Info};

impl Db {
    /// Writes these objects as they are: every column as the object holds
    /// it, its key included. No behaviour runs (`Tracking` leaves
    /// `created` and `updated` alone) and no hook. A row whose key is
    /// there is updated, so that an import run again replaces in place.
    /// Answers how many rows were written.
    ///
    /// All in one transaction: a row the database refuses leaves nothing
    /// written. An identity key goes on past the largest written. Two
    /// objects of one key are refused.
    ///
    /// A key to another table asks for its row to be there: that table is
    /// written first. A key to a row of the same table may come after it
    /// within 10,000 rows; past that, the parents come first.
    pub async fn bulk_restore<M>(&self, objects: &[M]) -> Result<u64, Error>
    where
        M: Object + Schema,
        M::Arrays: ArrayTexts,
    {
        self.writes::<M>()?;
        if objects.is_empty() {
            return Ok(0);
        }
        let keys = objects
            .iter()
            .map(|o| literal::<M>(o.value_of(M::PK)))
            .collect::<Result<Vec<Value>, Error>>()?;
        unique_values::<M>(keys.iter().map(|k| vec![k.clone()]), M::PK)?;
        let inserts: Vec<Insert<M>> = objects
            .iter()
            .zip(keys)
            .map(|(o, key)| o.insert_of().with_key(key))
            .collect();
        let statements = statements(inserts.iter().map(Insert::values));
        // Several statements even for one batch: the identity's.
        atomic(self, true, async |db: &Db| {
            let mut written = 0;
            for batch in &statements {
                let rows: Vec<Insert<M>> = batch.iter().map(|&i| inserts[i].clone()).collect();
                let sql = InsertMany::<M>::new(&rows)?
                    .on_conflict(replaced(&rows[0]))
                    .render_counted(&Postgres)?;
                written += db
                    .execute_info(&sql.text, &sql.params, Info::of::<M>(Kind::Insert))
                    .await?;
            }
            identity_past(db, M::TABLE, M::PK, M::COLUMN_DEFS).await?;
            Ok(written)
        })
        .await
    }
}

/// A row whose key is there takes every column of the one given; nothing,
/// when the key is all there is.
fn replaced<M: Object>(row: &Insert<M>) -> OnConflict {
    let target = Target {
        columns: vec![M::PK],
        condition: None,
    };
    let sets: Vec<Set> = row
        .values()
        .iter()
        .filter(|(c, _)| c.col != M::PK)
        .map(|(c, _)| Set::Excluded(c.col))
        .collect();
    match sets.is_empty() {
        true => OnConflict::Nothing(Some(target)),
        false => OnConflict::Update(target, sets),
    }
}
