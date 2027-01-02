//! What a `Db` tells of the statements it runs.
//!
//! An [`Observe`] is given to a `Db` ([`Db::observe`](super::Db::observe))
//! and is told of every statement that `Db`, its clones and its
//! transactions run, and of the tables each committed write changed. It is
//! how metrics count queries, and how a cache knows what a write made
//! stale: a write is told when it is kept, not before, and not at all when
//! it is rolled back.
//!
//! Each statement is also an event of `tracing`, with or without an
//! observer: at `debug` under the target `zeste::sql`, at `warn` past
//! `ZESTE_SLOW_QUERY_MS` (500 by default), its SQL at `trace`. Its parameters
//! are never logged: they are the users' data.

use crate::locks::Shared as _;
use std::sync::{Arc, OnceLock, RwLock};
use std::time::Duration;

/// What kind of statement ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A query (`SELECT`).
    Select,
    /// An `INSERT`.
    Insert,
    /// An `UPDATE`.
    Update,
    /// A `DELETE`.
    Delete,
    /// Hand-written SQL: zeste does not know what it does.
    Raw,
}

impl Kind {
    /// Its name in a log or a metric's label: `select`, `insert`, `update`,
    /// `delete`, `raw`.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Select => "select",
            Kind::Insert => "insert",
            Kind::Update => "update",
            Kind::Delete => "delete",
            Kind::Raw => "raw",
        }
    }

    /// Does a statement of this kind change rows of its table?
    pub fn writes(self) -> bool {
        matches!(self, Kind::Insert | Kind::Update | Kind::Delete)
    }
}

/// A statement that ran.
#[derive(Debug)]
pub struct Statement<'a> {
    /// What kind of statement it is.
    pub kind: Kind,
    /// The table of the model it was built for; `None` for hand-written SQL
    /// and for a query of any shape (`Db::rows`).
    pub table: Option<&'static str>,
    /// The database's name, as models call it (`default`).
    pub database: &'a str,
    /// Was it run on a replica, or a database only read?
    pub read_only: bool,
    /// Inside a transaction?
    pub in_transaction: bool,
    /// How long it took, the wait for a connection included.
    pub duration: Duration,
    /// Rows read, or rows changed; `None` when it failed.
    pub rows: Option<u64>,
    /// The error, when it failed.
    pub error: Option<String>,
    /// Its SQL, without the values of its parameters.
    pub sql: &'a str,
}

/// Told of the statements of a `Db`, and of what its writes changed.
///
/// Both functions are called on the task that runs the statement, after
/// it: they must be quick, and hand anything slow to a task of their own.
pub trait Observe: Send + Sync + 'static {
    /// A statement ran (or failed): told after it, with its duration.
    fn statement(&self, _statement: &Statement<'_>) {}

    /// A write was kept: committed, or run outside a transaction. `tables`
    /// are those it changed, each once.
    fn committed(&self, _database: &str, _tables: &[&'static str]) {}
}

/// The observers of one pool, shared by every `Db` made from it; and who
/// makes its uuid keys (`true`: the database), the application's choice.
#[derive(Default)]
pub(crate) struct Observers(
    RwLock<Vec<Arc<dyn Observe>>>,
    pub(crate) std::sync::atomic::AtomicBool,
);

impl Observers {
    pub(crate) fn add(&self, observer: Arc<dyn Observe>) {
        let mut list = self.0.writing();
        if !list.iter().any(|o| Arc::ptr_eq(o, &observer)) {
            list.push(observer);
        }
    }

    pub(crate) fn statement(&self, statement: &Statement<'_>) {
        log(statement);
        for observer in self.0.reading().iter() {
            observer.statement(statement);
        }
    }

    pub(crate) fn committed(&self, database: &str, tables: &[&'static str]) {
        if tables.is_empty() {
            return;
        }
        tracing::debug!(target: "zeste::sql", database, tables = ?tables, "committed");
        super::wrote::in_scope(tables);
        for observer in self.0.reading().iter() {
            observer.committed(database, tables);
        }
    }
}

fn slow() -> Duration {
    static SLOW: OnceLock<Duration> = OnceLock::new();
    *SLOW.get_or_init(|| {
        // A value that cannot be read is said when the application
        // starts (`settings::problems`), not here, once per statement.
        let ms = crate::settings::slow_query_ms().ok().flatten();
        Duration::from_millis(ms.unwrap_or(500))
    })
}

fn log(s: &Statement<'_>) {
    let ms = s.duration.as_secs_f64() * 1000.0;
    let table = s.table.unwrap_or("");
    let kind = s.kind.as_str();
    if let Some(error) = &s.error {
        tracing::debug!(target: "zeste::sql", kind, table, ms, error = %error, "statement failed");
    } else if s.duration >= slow() {
        tracing::warn!(target: "zeste::sql", kind, table, ms, rows = s.rows, sql = s.sql, "slow statement");
    } else {
        tracing::debug!(target: "zeste::sql", kind, table, ms, rows = s.rows, "statement");
    }
    tracing::trace!(target: "zeste::sql", sql = s.sql);
}
