//! Making a [`Db`]: a pool from a URL, a test's schema or pinned connection,
//! and the views of the same connections under another name or read-only.
//!
//! No connection is opened here: the pool opens them on the first statement
//! (`client`, in `postgres.rs`). What the pool and the statements share, the
//! observers and the uuid keys' maker, is set here too.

use std::sync::Arc;

use deadpool_postgres::{Manager, ManagerConfig, Pool, RecyclingMethod};
use tokio_postgres::NoTls;

use super::observe::Observe;
use super::{Conn, Db, Role, pinned};
use crate::Error;

impl Db {
    /// Prepares a pool to `url` (`postgres://user:password@host:port/database`).
    /// No connection is opened before the first query.
    pub fn connect(url: &str) -> Result<Db, Error> {
        Self::build(Self::config(url)?)
    }

    /// Like [`Db::connect`], with `schema` as the only `search_path`, so each
    /// test can work in its own schema.
    pub fn connect_with_schema(url: &str, schema: &str) -> Result<Db, Error> {
        if schema.is_empty()
            || !schema
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err(Error::Config(format!("invalid schema name: {schema:?}")));
        }
        Self::build(Self::schema_config(url, schema)?)
    }

    /// The configuration of [`Db::connect_with_schema`]: the URL's own
    /// `options` (a `TimeZone`, say) kept, the `search_path` after them.
    pub(super) fn schema_config(url: &str, schema: &str) -> Result<tokio_postgres::Config, Error> {
        let mut config = Self::config(url)?;
        // `public` stays visible: extensions (unaccent) live there.
        let search_path = format!("-c search_path={schema},public");
        let options = match config.get_options() {
            Some(theirs) if !theirs.trim().is_empty() => format!("{theirs} {search_path}"),
            _ => search_path,
        };
        config.options(options);
        Ok(config)
    }

    /// For tests: (re)creates the empty schema `schema` and connects to it.
    /// Everything the schema contained is destroyed.
    pub async fn connect_fresh_schema(url: &str, schema: &str) -> Result<Db, Error> {
        let db = Self::connect_with_schema(url, schema)?;
        Self::connect(url)?
            .batch_execute(&format!(
                "DROP SCHEMA IF EXISTS {schema} CASCADE; CREATE SCHEMA {schema};"
            ))
            .await?;
        Ok(db)
    }

    /// For tests: one connection to `url`, `schema` its `search_path` (as
    /// [`Db::connect_with_schema`]), in a transaction never committed:
    /// what it wrote is rolled back when the last `Db` made from it is
    /// dropped. See [`Db::is_pinned`] for what changes inside.
    pub async fn pinned(url: &str, schema: &str) -> Result<Db, Error> {
        Self::connect_with_schema(url, schema)?;
        let config = Self::schema_config(url, schema)?;
        let conn = pinned::PinConn::open(&config).await?;
        Ok(Db {
            conn: Conn::Pinned(conn),
            role: Arc::new(Role {
                database: zeste_query::DEFAULT_DATABASE.to_owned(),
                read_only: false,
                config: Arc::new(config),
            }),
            observers: Arc::default(),
            recording: None,
            locals: None,
        })
    }

    /// Whether this `Db` is a test's pinned connection ([`Db::pinned`]):
    /// one connection in one transaction, rolled back at the end. Inside
    /// it, [`Db::begin`] opens a savepoint, a statement outside any `Tx`
    /// one of its own (a failed statement does not abort what follows),
    /// statements run one at a time, and there is no pool
    /// ([`Db::pool_status`] is `None`). What spawns a task to write
    /// later (the audit log) writes at once instead.
    pub fn is_pinned(&self) -> bool {
        matches!(self.conn, Conn::Pinned(_) | Conn::PinnedTx(_))
    }

    /// Whether `self` and `other` run on the same connections (a pool, a
    /// transaction or a pinned connection), whatever their names.
    pub fn same_connections(&self, other: &Db) -> bool {
        match (&self.conn, &other.conn) {
            (Conn::Pool(a), Conn::Pool(b)) => {
                std::ptr::eq(a.manager() as *const _, b.manager() as *const _)
            }
            (Conn::Tx(a), Conn::Tx(b)) => Arc::ptr_eq(a, b),
            (Conn::Pinned(a), Conn::Pinned(b)) => Arc::ptr_eq(a, b),
            (Conn::PinnedTx(a), Conn::PinnedTx(b)) => Arc::ptr_eq(a, b),
            (Conn::Pinned(a), Conn::PinnedTx(b)) | (Conn::PinnedTx(b), Conn::Pinned(a)) => {
                Arc::ptr_eq(a, &b.pin)
            }
            _ => false,
        }
    }

    fn config(url: &str) -> Result<tokio_postgres::Config, Error> {
        url.parse().map_err(|e| Error::Config(format!("{e}")))
    }

    fn build(config: tokio_postgres::Config) -> Result<Db, Error> {
        let kept = Arc::new(config.clone());
        let manager = Manager::from_config(
            config,
            NoTls,
            ManagerConfig {
                recycling_method: RecyclingMethod::Fast,
            },
        );
        // A request does not wait for ever for a connection: after
        // `ZESTE_DB_POOL_WAIT_MS` it is an error, answered a 503.
        let wait = crate::settings::pool_wait_ms().map_err(Error::Config)?;
        let mut pool = Pool::builder(manager)
            .runtime(deadpool_postgres::Runtime::Tokio1)
            .wait_timeout(Some(std::time::Duration::from_millis(wait)));
        if let Some(size) = crate::settings::pool_size().map_err(Error::Config)? {
            pool = pool.max_size(size);
        }
        let pool = pool.build().map_err(|e| Error::Config(e.to_string()))?;
        Ok(Db {
            conn: Conn::Pool(pool),
            role: Arc::new(Role {
                database: zeste_query::DEFAULT_DATABASE.to_owned(),
                read_only: false,
                config: kept,
            }),
            observers: Arc::default(),
            recording: None,
            locals: None,
        })
    }

    /// The same connections, as the database the models call `name`
    /// (`#[model(database = "…")]`). Without it a `Db` is `default`.
    pub fn named(&self, name: &str) -> Db {
        Db {
            conn: self.conn.clone(),
            role: Arc::new(Role {
                database: name.to_owned(),
                read_only: self.role.read_only,
                config: self.role.config.clone(),
            }),
            observers: self.observers.clone(),
            recording: self.recording.clone(),
            locals: self.locals.clone(),
        }
    }

    /// The same connections, refusing every write of a model: a replica,
    /// or a database the application only reads.
    pub fn read_only(&self) -> Db {
        Db {
            conn: self.conn.clone(),
            role: Arc::new(Role {
                database: self.role.database.clone(),
                read_only: true,
                config: self.role.config.clone(),
            }),
            observers: self.observers.clone(),
            recording: self.recording.clone(),
            locals: self.locals.clone(),
        }
    }

    /// The name the models give its database (`default` unless [`Db::named`]).
    pub fn database(&self) -> &str {
        &self.role.database
    }

    /// Whether it refuses the writes of a model ([`Db::read_only`]).
    pub fn is_read_only(&self) -> bool {
        self.role.read_only
    }

    /// Tells `observer` of every statement of this `Db`, of every `Db` made
    /// from the same pool (before or after this call), and of their
    /// transactions. An observer given twice is kept once.
    pub fn observe(&self, observer: Arc<dyn Observe>) {
        self.observers.add(observer);
    }

    /// Who makes the keys of the models keyed by a uuid, for this `Db` and
    /// every `Db` of its pool: zeste (a version 7, the default) or the
    /// database. The application sets it when it builds its state
    /// (`Application::uuid_keys`).
    pub fn set_uuid_keys(&self, by: zeste_query::UuidKeys) {
        self.observers.1.store(
            by == zeste_query::UuidKeys::Database,
            std::sync::atomic::Ordering::Relaxed,
        );
    }

    /// Who makes the uuid keys: see [`Db::set_uuid_keys`].
    pub fn uuid_keys(&self) -> zeste_query::UuidKeys {
        match self.observers.1.load(std::sync::atomic::Ordering::Relaxed) {
            true => zeste_query::UuidKeys::Database,
            false => zeste_query::UuidKeys::Zeste,
        }
    }

    /// Tells the observers that hand-written SQL changed `table`: zeste does
    /// not read SQL to know it. Inside a transaction it is told on commit.
    pub fn wrote(&self, table: &'static str) {
        self.record_write(table);
    }

    /// The pool's connections: how many are open, how many are idle, how
    /// many may be. `None` inside a transaction.
    pub fn pool_status(&self) -> Option<PoolStatus> {
        match &self.conn {
            Conn::Pool(pool) => {
                let status = pool.status();
                Some(PoolStatus {
                    size: status.size,
                    available: status.available,
                    max_size: status.max_size,
                })
            }
            Conn::Tx(_) | Conn::Pinned(_) | Conn::PinnedTx(_) => None,
        }
    }
}

/// The connections of a pool ([`Db::pool_status`]).
#[derive(Debug, Clone, Copy)]
pub struct PoolStatus {
    /// The connections open.
    pub size: usize,
    /// The connections open and idle.
    pub available: usize,
    /// The most it may open.
    pub max_size: usize,
}
