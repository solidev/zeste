//! [`Error`]: what a statement, a pool or a migration can fail with.
//!
//! The API turns some into answers of their own (zeste-api's `ApiError`: a
//! `NotFound` is a 404, a `Pool` or a time-out a 503, a `Referenced` names what still
//! points to the row); the others are a 500.

use std::fmt;

/// Every error of zeste-db.
#[derive(Debug)]
pub enum Error {
    /// The query was rejected by the resolver, before any database access.
    Query(zeste_query::Error),
    /// Error returned by the database or while reading a column.
    #[cfg(feature = "postgres")]
    Database(tokio_postgres::Error),
    /// Could not get a connection from the pool.
    Pool(String),
    /// A setting, a URL, a migration's file or command line that cannot be
    /// read: the application's own mistake.
    Config(String),
    /// A query on a model was sent to another database than the model's.
    WrongDatabase {
        /// The model's table.
        table: &'static str,
        /// The database its model is in.
        expected: &'static str,
        /// The database the query was sent to.
        actual: String,
    },
    /// The row a write is about is not there (`station.save(&db)` of a
    /// station deleted since).
    NotFound(String),
    /// A write was sent to a database that is only read (a replica).
    ReadOnly(String),
    /// An upsert by columns found several rows where it looks for one:
    /// Django's `MultipleObjectsReturned`.
    Multiple(String),
    /// A deletion refused: rows of `by` (`table.column`) point to the rows
    /// deleted of `table`, by a key that neither cascades nor empties
    /// (`restrict`, `no_action`), and they are not deleted with them.
    Referenced {
        /// The table of the rows deleted.
        table: String,
        /// The column that points to them (`table.column`).
        by: String,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Query(e) => write!(f, "query rejected: {e}"),
            #[cfg(feature = "postgres")]
            Error::Database(e) => match e.as_db_error() {
                Some(db) => write!(f, "database: {db}"),
                // The driver says where ("error deserializing column 1")
                // and keeps why for its source: both are told.
                None => match std::error::Error::source(e) {
                    Some(why) => write!(f, "database: {e}: {why}"),
                    None => write!(f, "database: {e}"),
                },
            },
            Error::Pool(e) => write!(f, "connection pool: {e}"),
            Error::Config(e) => write!(f, "configuration: {e}"),
            Error::WrongDatabase {
                table,
                expected,
                actual,
            } => write!(
                f,
                "{table} is in the database `{expected}`: the query was sent to `{actual}`"
            ),
            Error::NotFound(what) => write!(f, "not found: {what}"),
            Error::Multiple(what) => write!(f, "several rows where one is looked for: {what}"),
            Error::Referenced { table, by } => {
                write!(f, "{table}: still referenced by {by}")
            }
            Error::ReadOnly(database) => {
                write!(
                    f,
                    "the database `{database}` is only read here: nothing can be written"
                )
            }
        }
    }
}

impl Error {
    /// A value bound to the statement that its parameter's type cannot
    /// take (a text where a date is compared, an integer out of range):
    /// refused by the driver before the statement runs. A value the
    /// client wrote (a cursor) is then the client's mistake.
    #[cfg(feature = "postgres")]
    pub fn is_parameter(&self) -> bool {
        let Error::Database(e) = self else {
            return false;
        };
        e.as_db_error().is_none() && e.to_string().starts_with("error serializing parameter")
    }

    /// Whether PostgreSQL ended the statement past its limit of time
    /// ([`Db::within`](crate::Db::within), `statement_timeout`): SQLSTATE
    /// `57014`, which it also gives to a statement an administrator
    /// cancels (`pg_cancel_backend`). An API answers it a 503.
    #[cfg(feature = "postgres")]
    pub fn is_timeout(&self) -> bool {
        matches!(self.sql_state(), Some(("57014", _)))
    }

    /// The database's error code (SQLSTATE: `2201B` for a regular
    /// expression it cannot read), and its message.
    #[cfg(feature = "postgres")]
    pub fn sql_state(&self) -> Option<(&str, &str)> {
        let Error::Database(e) = self else {
            return None;
        };
        let db = e.as_db_error()?;
        Some((db.code().code(), db.message()))
    }

    /// What a deletion of a row of `table` fails with: a foreign key that
    /// refuses it in the database (`ON DELETE RESTRICT`, `NO ACTION`)
    /// becomes [`Error::Referenced`], naming the table that still refers
    /// to the row, as zeste's own check of those keys does. A deletion
    /// cannot miss the row a key points to, so every foreign-key error of
    /// one is of this kind. Any other error is kept.
    #[cfg(feature = "postgres")]
    pub fn on_delete(self, table: &str) -> Error {
        let by = match (&self, self.constraint()) {
            (Error::Database(e), Some((Constraint::ForeignKey, _))) => e
                .as_db_error()
                .and_then(|db| db.table())
                .unwrap_or("another table")
                .to_owned(),
            _ => return self,
        };
        Error::Referenced {
            table: table.to_owned(),
            by,
        }
    }

    /// If the database refused a write because of a constraint (unique,
    /// foreign key, check, not null): which kind, and the constraint's name.
    #[cfg(feature = "postgres")]
    pub fn constraint(&self) -> Option<(Constraint, &str)> {
        use tokio_postgres::error::SqlState;
        let Error::Database(e) = self else {
            return None;
        };
        let db = e.as_db_error()?;
        let code = db.code();
        let kind = if *code == SqlState::UNIQUE_VIOLATION {
            Constraint::Unique
        } else if *code == SqlState::FOREIGN_KEY_VIOLATION
            // PostgreSQL 18 reports an `ON DELETE RESTRICT` key apart.
            || *code == SqlState::RESTRICT_VIOLATION
        {
            Constraint::ForeignKey
        } else if *code == SqlState::NOT_NULL_VIOLATION {
            Constraint::NotNull
        } else if *code == SqlState::CHECK_VIOLATION {
            Constraint::Check
        } else {
            return None;
        };
        // A NOT NULL violation names a column, not a constraint.
        Some((kind, db.constraint().or(db.column()).unwrap_or("")))
    }
}

/// The kind of constraint a write violated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Constraint {
    /// A `UNIQUE` constraint, or the primary key.
    Unique,
    /// A foreign key.
    ForeignKey,
    /// A `NOT NULL`.
    NotNull,
    /// A `CHECK` condition.
    Check,
}

impl std::error::Error for Error {}

impl From<zeste_query::Error> for Error {
    fn from(e: zeste_query::Error) -> Self {
        Error::Query(e)
    }
}

#[cfg(feature = "postgres")]
impl From<tokio_postgres::Error> for Error {
    fn from(e: tokio_postgres::Error) -> Self {
        Error::Database(e)
    }
}

/// An error and what caused it, down to the last: the driver says "db
/// error" and keeps PostgreSQL's own sentence for its source. A cause the
/// text already holds is not said twice.
#[cfg(feature = "postgres")]
pub(crate) fn with_sources(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        let said = cause.to_string();
        if !text.contains(&said) {
            text = format!("{text}: {said}");
        }
        source = cause.source();
    }
    text
}
