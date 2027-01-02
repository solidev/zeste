//! A limit of time on each statement ([`Db::within`]), held by PostgreSQL
//! (`statement_timeout`), and what a transaction starts with ([`Start`]):
//! its locals and its limit, sent with its `BEGIN` or its `SAVEPOINT`.
//!
//! The setting is local to a transaction. A statement under a limit runs
//! in one of its own, or in a savepoint of the transaction open: the limit
//! ends with it. A savepoint released leaves its settings to the outer
//! transaction, so the limit found on the way in is put back on the way
//! out; one rolled back to takes its settings with it.

use std::time::Duration;

use tokio_postgres::{Client, SimpleQueryMessage};

use super::Db;
use crate::Error;

/// The settings a transaction starts with, as SQL.
pub(super) struct Start {
    locals: Option<String>,
    limit: Option<String>,
}

impl Start {
    pub(super) fn of(db: &Db) -> Start {
        Start {
            locals: db.locals.as_ref().map(|locals| locals.statement()),
            limit: db.limit.map(|limit| timeout(&milliseconds(limit))),
        }
    }

    /// `BEGIN` and the settings, in one round trip.
    pub(super) fn begin(&self) -> String {
        let settings = [self.locals.as_deref(), self.limit.as_deref()];
        std::iter::once("BEGIN")
            .chain(settings.into_iter().flatten())
            .collect::<Vec<_>>()
            .join("; ")
    }

    /// `SAVEPOINT name` and the settings, in one round trip. Gives what
    /// goes before its release: the statement that puts back the limit it
    /// found, or nothing.
    pub(super) async fn savepoint(&self, client: &Client, name: &str) -> Result<String, Error> {
        let mut sql = format!("SAVEPOINT {name}");
        if let Some(locals) = &self.locals {
            sql.push_str(&format!("; {locals}"));
        }
        let Some(limit) = &self.limit else {
            client.batch_execute(&sql).await?;
            return Ok(String::new());
        };
        sql.push_str(&format!(
            "; SELECT current_setting('statement_timeout') AS {FOUND}; {limit}"
        ));
        let answers = client.simple_query(&sql).await?;
        let found = answers.iter().find_map(|answer| match answer {
            SimpleQueryMessage::Row(row) => row.try_get(FOUND).ok().flatten(),
            _ => None,
        });
        Ok(found.map_or_else(String::new, |found| format!("{}; ", timeout(found))))
    }
}

/// The column the limit found is read under.
const FOUND: &str = "zeste_timeout_found";

/// The statement that limits each of the transaction's to `value`, as
/// PostgreSQL writes it (`300ms`, `2s`, `0`: none).
fn timeout(value: &str) -> String {
    format!(
        "SELECT set_config('statement_timeout', '{}', true)",
        value.replace('\'', "''")
    )
}

/// A limit as PostgreSQL takes it: whole milliseconds, rounded up, never
/// `0`, which is no limit.
fn milliseconds(limit: Duration) -> String {
    let whole = limit.as_nanos().div_ceil(1_000_000);
    let most = i32::MAX.unsigned_abs().into();
    format!("{}ms", whole.clamp(1, most))
}

impl Db {
    /// The same connections, each statement ended by PostgreSQL past
    /// `limit`: its error is [`Error::is_timeout`]. The request's settings
    /// ([`Db::with_locals`]) stay.
    ///
    /// ```ignore
    /// # // from: examples/queries/src/reading.rs#within
    /// let quick = db.within(Duration::from_millis(300));
    /// let counted = match quick.count(&query).await {
    ///     Err(e) if e.is_timeout() => None,
    ///     count => Some(count?),
    /// };
    /// ```
    ///
    /// The limit is each statement's, not that of all of them together.
    /// Outside a transaction, a statement runs in a short one of its own,
    /// which carries the limit: two round trips more, and no statement
    /// that refuses a transaction (`VACUUM`, `CREATE INDEX CONCURRENTLY`).
    /// In a transaction, it runs in a savepoint: one that fails is undone
    /// alone, the transaction goes on, and its own limit is as it was.
    /// [`Db::begin`] opens a transaction whose every statement has the
    /// limit.
    pub fn within(&self, limit: Duration) -> Db {
        Db {
            limit: Some(limit),
            ..self.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limit_is_whole_milliseconds_and_never_none() {
        let ms = |limit| milliseconds(limit);
        assert_eq!(ms(Duration::from_millis(300)), "300ms");
        assert_eq!(ms(Duration::from_secs(2)), "2000ms");
        assert_eq!(ms(Duration::from_micros(1500)), "2ms");
        assert_eq!(ms(Duration::ZERO), "1ms");
        assert_eq!(ms(Duration::MAX), "2147483647ms");
    }

    #[test]
    fn a_transaction_begins_with_its_settings() {
        let start = |locals: Option<&str>, limit: Option<&str>| Start {
            locals: locals.map(str::to_owned),
            limit: limit.map(timeout),
        };
        assert_eq!(start(None, None).begin(), "BEGIN");
        assert_eq!(
            start(Some("SELECT 1"), Some("300ms")).begin(),
            "BEGIN; SELECT 1; SELECT set_config('statement_timeout', '300ms', true)"
        );
    }
}
