//! `db.chunks(&query, size)`: a large read in chunks, Django's
//! `.iterator(chunk_size=…)`. Each chunk is one statement (zeste-query's
//! `Query::chunk`: the query's conditions, `key > last`, ordered by the
//! key, `LIMIT size`), read whole into a `Vec`; nothing is held between
//! two chunks (no transaction, no cursor, no connection), so the loop may
//! write with the same `db`.

use zeste_query::{ChunkRow, Key, Keyed, Query, Value};

use super::super::Info;
use super::super::observe::Kind;
use super::super::row::{FromColumn, FromRow, Row, get};
use crate::{Db, Error};

/// A query read in chunks: [`Chunks::next`] gives the next one. Made by
/// [`Db::chunks`].
pub struct Chunks<'db, M, Out> {
    db: &'db Db,
    query: Query<M, Out>,
    /// The rows of a chunk.
    size: u64,
    /// The last key read: the next chunk starts after it.
    after: Option<Value>,
    /// What the query's `limit` leaves to read.
    left: Option<u64>,
    /// A chunk came back shorter than asked: there is no other.
    done: bool,
}

impl Db {
    /// The rows of `query` in chunks of `size` (`0` is read as 1), in the
    /// order of the model's key, whatever order the query was given:
    ///
    /// ```ignore
    /// # // from: examples/queries/src/reading.rs#chunks
    /// let mut chunks = db.chunks(&query, 2_000);
    /// while let Some(reservations) = chunks.next().await? {
    ///     // The database is free: write here.
    ///     for reservation in &reservations {
    ///         let update = Update::<Reservation>::new()
    ///             .filter(Reservation::id().eq(reservation.id))
    ///             .set(Reservation::seat(), reservation.seat + 10)
    ///             .set(Reservation::to_reseat(), false);
    ///         count += db.execute(&update).await?;
    ///     }
    /// }
    /// ```
    ///
    /// A chunk is the model for a query of its columns, the tuple or the
    /// `Row` a `select` chose (its key read apart, not given). The
    /// query's `limit` is the total read; an offset or a grouping is an
    /// error at the first chunk.
    ///
    /// What a walk sees: a row is read once at most (the key only
    /// grows); a row inserted with a key above the last read is seen, a
    /// row changed is read as it is when its chunk is read, a row deleted
    /// before its chunk is not. In a transaction (a pinned `db`), one
    /// snapshot of the isolation the transaction has.
    pub fn chunks<M: Keyed, Out>(&self, query: &Query<M, Out>, size: u32) -> Chunks<'_, M, Out> {
        Chunks {
            db: self,
            query: query.clone(),
            size: u64::from(size.max(1)),
            after: None,
            left: query.chunks_total(),
            done: false,
        }
    }
}

impl<M, Out> Chunks<'_, M, Out>
where
    M: Keyed,
    M::Raw: FromColumn,
    Out: ChunkRow<M>,
    Out::Row: FromRow,
{
    /// The next chunk, in the order of the key; `None` once the rows are
    /// all read (a chunk shorter than asked is the last: no empty query
    /// after it).
    pub async fn next(&mut self) -> Result<Option<Vec<Out::Row>>, Error> {
        let size = match self.left {
            Some(left) => left.min(self.size),
            None => self.size,
        };
        if self.done || size == 0 {
            return Ok(None);
        }
        self.db.reads::<M>()?;
        let select = self.query.chunk(self.after.clone(), size)?;
        let rows = self.db.select(&select, Info::of::<M>(Kind::Select)).await?;
        let read = rows.len() as u64;
        self.done = read < size;
        if let Some(left) = &mut self.left {
            *left -= read;
        }
        let Some(last) = rows.last() else {
            return Ok(None);
        };
        self.after = Some(last_key::<M>(last)?);
        rows.iter()
            .map(|row| Out::Row::from_row(row, 0))
            .collect::<Result<_, _>>()
            .map(Some)
    }
}

/// The key a chunk's row was read with: its last column.
fn last_key<M: Keyed>(row: &Row) -> Result<Value, Error>
where
    M::Raw: FromColumn,
{
    let key: M::Raw = get(row, row.len() - 1)?;
    Ok(key.value())
}
