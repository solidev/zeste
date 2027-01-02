//! PostgreSQL engine: `tokio-postgres` and a `deadpool` pool.
//!
//! [`Db`] is defined here with what every statement goes through: the
//! connection it borrows (`client`), the observers it reports to (`report`),
//! the checks of its database and of read-only (`reads`, `writes`). Its
//! public methods are in the children, by concern:
//!
//! - `connect.rs`: making a `Db` (a pool, a test's schema, a pinned
//!   connection) and its views under another name or read-only;
//! - `tx.rs`: [`Tx`], a transaction, and [`Db::begin`];
//! - `limit.rs`: a limit of time on each statement, [`Db::within`];
//! - `read.rs`: the rows of a query as models, partial models, tuples, a
//!   count;
//! - `write.rs`: updates, inserts, deletes and hand-written statements.
//!
//! The other modules are the engine's own types: how a row is read
//! (`row.rs`, `partial.rs`, `nested.rs`, `loaders.rs`), keys (`id.rs`),
//! PostGIS ([`geo`]), files, the schema and its migrations ([`schema`],
//! [`migrations`], [`inspect`]), the statements' observers ([`observe`]).

mod bulk;
pub mod cluster;
mod connect;
pub mod files;
pub mod fixtures;
pub mod geo;
mod id;
pub mod inspect;
mod limit;
mod listen;
mod loaders;
mod locals;
pub mod migrations;
pub mod nested;
pub mod observe;
mod params;
mod partial;
mod pinned;
mod read;
mod recording;
mod row;
mod savepoint;
pub mod schema;
pub mod statement;
#[cfg(test)]
mod tests;
mod tx;
pub mod types;
mod upsert;
mod write;
mod wrote;

pub use connect::PoolStatus;
pub use listen::Listener;
pub use tx::Tx;

use crate::locks::Held as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use deadpool_postgres::{Object, Pool};
use tokio_postgres::types::ToSql;
use zeste_query::dialect::Postgres;
use zeste_query::{Model, Select, Sql, Value};

pub use id::{Id, InvalidKey};
pub use locals::{Locals, ToLocal};
pub use nested::{NestedRow, Nests};
pub use partial::{Partial, PartialModel};
pub use read::{Batches, Chunks, Rows};
pub use recording::{Recording, record};
#[doc(hidden)]
pub use row::Reads;
pub use row::{FromColumn, FromPartialRow, FromRow, Row, get};
pub use wrote::wrote;

use crate::Error;
use observe::{Kind, Observers, Statement};
use params::Param;

/// Where queries run: a connection pool or, inside a transaction, the
/// connection that holds it. Cheap to clone: it is what the context of an
/// HTTP request carries.
///
/// Code that takes a `&Db` works unchanged inside a transaction: pass it
/// [`Tx::db`].
#[derive(Clone)]
pub struct Db {
    conn: Conn,
    role: Arc<Role>,
    /// Shared by every `Db` made from the same pool.
    observers: Arc<Observers>,
    /// Keeps the SQL of its statements ([`Db::recording`]).
    recording: Option<Recording>,
    /// What its transactions start with ([`Db::with_locals`]).
    locals: Option<Arc<Locals>>,
    /// How long each of its statements may take ([`Db::within`]).
    limit: Option<std::time::Duration>,
}

/// What a statement is, for its observers.
#[derive(Clone, Copy)]
struct Info {
    kind: Kind,
    table: Option<&'static str>,
}

impl Info {
    fn of<M: Model>(kind: Kind) -> Info {
        Info {
            kind,
            table: Some(M::TABLE),
        }
    }

    const RAW: Info = Info {
        kind: Kind::Raw,
        table: None,
    };

    const SELECT: Info = Info {
        kind: Kind::Select,
        table: None,
    };
}

/// Which database a `Db` is, and what may be done with it.
#[derive(Debug)]
struct Role {
    /// The name the models refer to (`Model::DATABASE`).
    database: String,
    read_only: bool,
    /// How its connections are opened: what a connection of its own is
    /// opened with ([`Db::listen`]).
    config: Arc<tokio_postgres::Config>,
}

#[derive(Clone)]
enum Conn {
    Pool(Pool),
    Tx(Arc<TxConn>),
    /// A test's connection, in a transaction never committed
    /// ([`Db::pinned`]): at its root, or in a savepoint (a `Tx`'s).
    Pinned(Arc<pinned::PinConn>),
    PinnedTx(Arc<pinned::Savepoint>),
}

/// The connection of an open transaction.
struct TxConn {
    client: Option<Object>,
    finished: AtomicBool,
    /// The tables its statements changed, told to the observers on commit.
    wrote: Mutex<Vec<&'static str>>,
    /// The savepoints opened in it, counted (`savepoint.rs`).
    next: std::sync::atomic::AtomicU64,
    /// What savepoints dropped unfinished wait for: sent before the next
    /// statement.
    pending: Mutex<Vec<String>>,
}

impl Drop for TxConn {
    fn drop(&mut self) {
        // Neither committed nor rolled back: the connection must not go back
        // to the pool with a transaction open. Closing it makes the server
        // roll back.
        if !self.finished.load(Ordering::SeqCst)
            && let Some(client) = self.client.take()
        {
            drop(Object::take(client));
        }
    }
}

/// A connection borrowed for one statement.
enum Handle {
    Pooled(Box<Object>),
    Tx(Arc<TxConn>),
    Pinned(pinned::Held),
}

/// PostgreSQL takes at most 65,535 parameters a statement: said in words
/// before it is sent, rather than by the protocol's own error.
fn too_many(params: &[Value]) -> Result<(), Error> {
    const MOST: usize = 65_535;
    match params.len() > MOST {
        true => Err(Error::Query(zeste_query::Error::Unsupported(format!(
            "the statement has {} parameters and PostgreSQL takes {MOST} at most: a long list \
             of values is one parameter when its values are literals of one kind; give this \
             one as an array, or in several statements",
            params.len()
        )))),
        false => Ok(()),
    }
}

impl Handle {
    #[allow(
        clippy::expect_used,
        reason = "a transaction holds its connection until it is dropped, and is not read after"
    )]
    fn pg(&self) -> &tokio_postgres::Client {
        match self {
            Handle::Pooled(client) => client,
            Handle::Tx(tx) => tx.client.as_ref().expect("present until drop"),
            Handle::Pinned(held) => &held.pin.client,
        }
    }

    /// After the statement (`ok` whether it succeeded): on a pinned
    /// connection's root, its own savepoint released or rolled back to.
    async fn done(&self, ok: bool) -> Result<(), Error> {
        match self {
            Handle::Pinned(held) => held.done(ok).await,
            _ => Ok(()),
        }
    }
}

impl Db {
    fn record_write(&self, table: &'static str) {
        match &self.conn {
            Conn::Tx(tx) => {
                let mut wrote = tx.wrote.held();
                if !wrote.contains(&table) {
                    wrote.push(table);
                }
            }
            Conn::PinnedTx(savepoint) => {
                let mut wrote = savepoint.wrote.held();
                if !wrote.contains(&table) {
                    wrote.push(table);
                }
            }
            Conn::Pool(_) | Conn::Pinned(_) => {
                self.observers.committed(&self.role.database, &[table])
            }
        }
    }

    /// Reports a statement that ran, and the write it made.
    fn report(&self, info: Info, sql: &str, started: Instant, outcome: Result<u64, &Error>) {
        if let Some(recording) = &self.recording {
            recording.push(sql);
        }
        recording::in_scope(sql);
        self.observers.statement(&Statement {
            kind: info.kind,
            table: info.table,
            database: &self.role.database,
            read_only: self.role.read_only,
            in_transaction: self.in_transaction(),
            duration: started.elapsed(),
            rows: outcome.as_ref().ok().copied(),
            error: outcome.as_ref().err().map(|e| e.to_string()),
            sql,
        });
        if let (Ok(_), true, Some(table)) = (outcome, info.kind.writes(), info.table) {
            self.record_write(table);
        }
    }

    /// A model is only queried on its own database.
    fn reads<M: Model>(&self) -> Result<(), Error> {
        if M::DATABASE == self.role.database {
            Ok(())
        } else {
            Err(Error::WrongDatabase {
                table: M::TABLE,
                expected: M::DATABASE,
                actual: self.role.database.clone(),
            })
        }
    }

    fn writes<M: Model>(&self) -> Result<(), Error> {
        self.reads::<M>()?;
        match self.role.read_only {
            true => Err(Error::ReadOnly(self.role.database.clone())),
            false => Ok(()),
        }
    }

    async fn client(&self) -> Result<Handle, Error> {
        match &self.conn {
            Conn::Pool(pool) => pool
                .get()
                .await
                .map(|client| Handle::Pooled(Box::new(client)))
                .map_err(|e| match e {
                    deadpool_postgres::PoolError::Timeout(_) => {
                        let status = pool.status();
                        Error::Pool(format!(
                            "no connection was free in time: the {} connections of the pool \
                             are in use and {} requests wait ({} and {} set the size and the \
                             wait). A statement that never ends holds one: PostgreSQL's \
                             `statement_timeout` ends it",
                            status.max_size,
                            status.waiting,
                            crate::settings::POOL_SIZE,
                            crate::settings::POOL_WAIT_MS
                        ))
                    }
                    other => Error::Pool(crate::error::with_sources(&other)),
                }),
            Conn::Tx(tx) => {
                tx.flush().await?;
                Ok(Handle::Tx(tx.clone()))
            }
            Conn::Pinned(pin) => Ok(Handle::Pinned(pin.hold(true).await?)),
            Conn::PinnedTx(savepoint) => Ok(Handle::Pinned(savepoint.pin.hold(false).await?)),
        }
    }

    /// Runs a rendered statement under the settings it carries.
    async fn run(&self, sql: &Sql, info: Info) -> Result<Vec<Row>, Error> {
        self.under(&sql.settings, async |db: &Db| db.run_text(sql, info).await)
            .await
    }

    /// `body` under a statement's settings: set for the transaction open,
    /// or for one of its own.
    async fn under<T>(
        &self,
        settings: &[(&'static str, String)],
        body: impl AsyncFnOnce(&Db) -> Result<T, Error>,
    ) -> Result<T, Error> {
        if settings.is_empty() {
            return body(self).await;
        }
        let set = async |db: &Db| {
            set_local(db, settings).await?;
            body(db).await
        };
        match self.in_transaction() && self.limit.is_none() {
            true => set(self).await,
            false => self.wrapped(set).await,
        }
    }

    /// Runs its text and its parameters, its settings left to the caller.
    async fn run_text(&self, sql: &Sql, info: Info) -> Result<Vec<Row>, Error> {
        if self.wraps(info.kind.writes()) {
            return Box::pin(self.wrapped(async |db: &Db| db.run_text(sql, info).await)).await;
        }
        let started = Instant::now();
        let result = self.run_unreported(sql).await;
        self.report(
            info,
            &sql.text,
            started,
            result.as_ref().map(|rows| rows.len() as u64),
        );
        result
    }

    async fn run_unreported(&self, sql: &Sql) -> Result<Vec<Row>, Error> {
        too_many(&sql.params)?;
        let (params, client) = (Self::params(&sql.params), self.client().await?);
        let refs: Vec<&(dyn ToSql + Sync)> =
            params.iter().map(|p| p as &(dyn ToSql + Sync)).collect();
        let result = client.pg().query(sql.text.as_str(), &refs).await;
        client.done(result.is_ok()).await?;
        Ok(result?)
    }

    fn params(values: &[Value]) -> Vec<Param<'_>> {
        values.iter().map(Param).collect()
    }

    /// Does a statement run in a transaction of its own (a savepoint in
    /// one open)? Under a limit, so that the limit ends with it; a write
    /// (`writes`), so that it starts with this `Db`'s locals.
    fn wraps(&self, writes: bool) -> bool {
        self.limit.is_some() || (writes && self.locals.is_some() && !self.in_transaction())
    }

    /// `body` in a transaction of its own (which starts with the locals
    /// and the limit), committed when it succeeds.
    async fn wrapped<T>(
        &self,
        body: impl AsyncFnOnce(&Db) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let tx = self.begin().await?;
        match body(tx.db()).await {
            Ok(value) => {
                tx.commit().await?;
                Ok(value)
            }
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }

    async fn query(&self, select: &Select) -> Result<Vec<Row>, Error> {
        self.select(select, Info::SELECT).await
    }

    async fn select(&self, select: &Select, info: Info) -> Result<Vec<Row>, Error> {
        self.run(&select.render(&Postgres)?, info).await
    }
}

/// A statement's own settings (`.vector_scan(..)`, `.similar_to(..)`), for
/// its transaction alone:
/// `set_config(name, value, true)` is `SET LOCAL`, its value a parameter.
async fn set_local(db: &Db, settings: &[(&'static str, String)]) -> Result<(), Error> {
    for (name, value) in settings {
        let params = [Value::Text((*name).to_owned()), Value::Text(value.clone())];
        let set = Sql {
            text: "SELECT set_config($1, $2, true)".to_owned(),
            params: params.into(),
            settings: Vec::new(),
        };
        db.run_text(&set, Info::RAW).await?;
    }
    Ok(())
}
