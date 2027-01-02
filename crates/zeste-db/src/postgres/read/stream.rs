//! `db.stream(&query)`: the rows of a query as they come, in the query's
//! order, without holding them: what an export of a large table sends.
//!
//! The query is a server-side cursor (`DECLARE … CURSOR FOR`), read by
//! `FETCH FORWARD n`: each fetch is a statement of its own, so other
//! statements may run between two (a batch's loaders, on the same
//! transaction). Outside a transaction the stream opens one, holding a
//! connection of the pool until it ends; inside one (a `Tx`, a test's
//! pinned connection), the cursor lives in it.
//!
//! Unlike [`Db::chunks`], which orders by the key and holds nothing between
//! two chunks, a stream keeps any order and sees one snapshot.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};

use zeste_query::dialect::Postgres;
use zeste_query::{Model, Query, Select, Sql};

use super::super::observe::Kind;
use super::super::partial::Partial;
use super::super::row::{FromPartialRow, FromRow, Reads, Row, reader};
use super::super::{Db, Info, Tx};
use crate::Error;

/// The rows a fetch asks for when nothing else is said.
const FETCHED: u32 = 1_000;

/// Each cursor's name is its own, in the process.
static CURSORS: AtomicU64 = AtomicU64::new(1);

/// How a stream reads a row.
type Reader<R> = Box<dyn Fn(&Row) -> Result<R, Error> + Send + Sync>;

/// The rows of a query, as they come: [`Rows::next`] one at a time,
/// [`Rows::batch`] or [`Rows::batches`] by groups. Made by [`Db::stream`].
///
/// Dropped before its end, its transaction is rolled back (the cursor
/// closed) and its connection given back.
pub struct Rows<R> {
    db: Db,
    /// The query, rendered; taken when the cursor is declared.
    sql: Option<Result<Sql, Error>>,
    /// The query's settings, for each fetch in the caller's transaction,
    /// where another statement may have set its own meanwhile.
    settings: Vec<(&'static str, String)>,
    info: Info,
    read: Reader<R>,
    /// The cursor, once declared.
    open: Option<Open>,
    /// Rows fetched and not given yet.
    buffer: VecDeque<R>,
    /// The rows of one fetch.
    fetch: u32,
    done: bool,
}

/// A declared cursor: where it lives, its transaction if it opened one.
struct Open {
    db: Db,
    tx: Option<Tx>,
    cursor: String,
}

impl Db {
    /// The models of `query` as they come, in its order: a table too
    /// large to hold, sent as it is read (an export).
    ///
    /// ```ignore
    /// # // from: examples/queries/src/reading.rs#stream
    /// let query = Query::<Reservation>::new().order_by([Reservation::seat().asc()]);
    /// let mut rows = db.stream(&query);
    /// while let Some(batch) = rows.batch(1_000).await? {
    ///     // What goes with the batch may be read from `db` here.
    ///     for reservation in batch {
    ///         writeln!(out, "{},{}", reservation.seat, reservation.passenger)?;
    ///     }
    /// }
    /// ```
    ///
    /// Outside a transaction, a stream holds a connection of the pool
    /// until its end (or until it is dropped): a pool of 10 serves 10
    /// streams at once, nothing else. Read a large table to change it with
    /// [`Db::chunks`], which holds nothing between two chunks.
    pub fn stream<M: Model + FromRow>(&self, query: &Query<M>) -> Rows<M> {
        let checked = self.reads::<M>();
        Rows::new(
            self,
            query.as_select(),
            checked,
            Info::of::<M>(Kind::Select),
            |row| M::from_row(row, 0),
        )
    }

    /// The rows of any query (a tuple of columns, a `Row`), as they come:
    /// [`Db::stream`] for [`Db::rows`].
    pub fn stream_rows<R: 'static>(
        &self,
        select: &impl zeste_query::Readable<R, Shape: Reads<R>>,
    ) -> Rows<R> {
        let read = reader(select);
        Rows::new(self, select.as_select(), Ok(()), Info::SELECT, read)
    }

    /// [`Db::stream`] with only `columns` read (and the key): for what
    /// builds the list from a derive (an export, from a serializer's
    /// fields).
    #[doc(hidden)]
    pub fn stream_partial_named<M: Model + FromPartialRow>(
        &self,
        query: &Query<M>,
        columns: &[&'static str],
    ) -> Rows<M> {
        let mut columns: Vec<&'static str> = columns.to_vec();
        if !columns.contains(&M::PK) {
            columns.insert(0, M::PK);
        }
        let (select, checked) = (query.only(&columns), self.reads::<M>());
        Rows::new(
            self,
            &select,
            checked,
            Info::of::<M>(Kind::Select),
            move |row| {
                let partial =
                    Partial::new_unchecked(M::from_partial_row(row, 0, &columns)?, &columns);
                Ok(partial.into_inner_unchecked())
            },
        )
    }
}

impl<R> Rows<R> {
    fn new(
        db: &Db,
        select: &Select,
        checked: Result<(), Error>,
        info: Info,
        read: impl Fn(&Row) -> Result<R, Error> + Send + Sync + 'static,
    ) -> Rows<R> {
        // The model's database checked, the query rendered: an error is
        // the first fetch's.
        let sql = checked.and_then(|()| Ok(select.render(&Postgres)?));
        Rows {
            db: db.clone(),
            sql: Some(sql),
            settings: Vec::new(),
            info,
            read: Box::new(read),
            open: None,
            buffer: VecDeque::new(),
            fetch: FETCHED,
            done: false,
        }
    }

    /// The rows each round trip fetches (1,000 by default; `0` is 1).
    pub fn fetching(mut self, rows: u32) -> Rows<R> {
        self.fetch = rows.max(1);
        self
    }

    /// The next row; `None` at the end, where the transaction the stream
    /// opened is ended and its connection given back.
    pub async fn next(&mut self) -> Result<Option<R>, Error> {
        if self.buffer.is_empty() {
            self.fill(self.fetch).await?;
        }
        Ok(self.buffer.pop_front())
    }

    /// The next `size` rows (fewer at the end); `None` once every row was
    /// given.
    pub async fn batch(&mut self, size: usize) -> Result<Option<Vec<R>>, Error> {
        let size = size.max(1);
        if self.buffer.len() < size {
            let wanted = u32::try_from(size - self.buffer.len()).unwrap_or(u32::MAX);
            self.fill(wanted).await?;
        }
        let take = size.min(self.buffer.len());
        match take {
            0 => Ok(None),
            _ => Ok(Some(self.buffer.drain(..take).collect())),
        }
    }

    /// The rows by batches of `size`: for loaders, which read a batch's
    /// relations in one query each.
    pub fn batches(self, size: usize) -> Batches<R> {
        Batches { rows: self, size }
    }

    /// Fetches up to `rows` more rows into the buffer; at the end, closes
    /// the cursor and ends its transaction.
    async fn fill(&mut self, rows: u32) -> Result<(), Error> {
        if self.done {
            return Ok(());
        }
        if self.open.is_none() {
            self.open = Some(self.declare().await?);
        }
        let Some(open) = &self.open else {
            return Ok(());
        };
        let fetch = Sql {
            text: format!("FETCH FORWARD {rows} FROM {}", open.cursor),
            params: Vec::new(),
            settings: self.settings.clone(),
        };
        let fetched = open.db.run(&fetch, self.info).await?;
        let count = fetched.len();
        for row in &fetched {
            self.buffer.push_back((self.read)(row)?);
        }
        if count < rows as usize {
            self.done = true;
            self.close().await?;
        }
        Ok(())
    }

    /// Declares the cursor: in this `Db`'s transaction, or in one of its
    /// own.
    async fn declare(&mut self) -> Result<Open, Error> {
        let sql = self.sql.take().unwrap_or_else(|| {
            Err(Error::Config(
                "a stream's query was declared twice".to_owned(),
            ))
        })?;
        let (db, tx) = match self.db.in_transaction() {
            true => (self.db.clone(), None),
            false => {
                let tx = self.db.begin().await?;
                (tx.db().clone(), Some(tx))
            }
        };
        if tx.is_none() {
            self.settings.clone_from(&sql.settings);
        }
        let cursor = format!("zeste_stream_{}", CURSORS.fetch_add(1, Ordering::Relaxed));
        let declare = Sql {
            text: format!("DECLARE {cursor} NO SCROLL CURSOR FOR {}", sql.text),
            params: sql.params,
            settings: sql.settings,
        };
        db.run(&declare, Info::RAW).await?;
        Ok(Open { db, tx, cursor })
    }

    /// Closes the cursor, and commits the transaction it opened (it only
    /// read).
    async fn close(&mut self) -> Result<(), Error> {
        let Some(open) = self.open.take() else {
            return Ok(());
        };
        match open.tx {
            Some(tx) => tx.commit().await,
            None => {
                open.db
                    .batch_execute(&format!("CLOSE {}", open.cursor))
                    .await
            }
        }
    }
}

impl<R> Drop for Rows<R> {
    fn drop(&mut self) {
        // Dropped before its end: its own transaction rolled back, so that
        // its connection goes back to the pool (a transaction dropped
        // closes its connection instead). A cursor in the caller's
        // transaction is closed with it.
        let Some(Open { tx: Some(tx), .. }) = self.open.take() else {
            return;
        };
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                let _ = tx.rollback().await;
            });
        }
    }
}

/// A stream's rows by batches ([`Rows::batches`]).
pub struct Batches<R> {
    rows: Rows<R>,
    size: usize,
}

impl<R> Batches<R> {
    /// The next batch; `None` at the end.
    pub async fn next(&mut self) -> Result<Option<Vec<R>>, Error> {
        self.rows.batch(self.size).await
    }
}
