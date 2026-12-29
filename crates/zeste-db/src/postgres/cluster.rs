//! A database served by several servers: one that is written, the primary,
//! and copies of it that are only read, the replicas.
//!
//! A replica is always a little behind. Most reads do not care. A read
//! that follows a write does: it must see what was written. So a write
//! leaves a [`Position`], how far the primary's log had got, and a read
//! that comes with a position only goes to a replica that has replayed the
//! log that far; otherwise it goes to the primary.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use zeste_query::Value;

use super::Db;
use crate::Error;

/// A place in the primary's write-ahead log (PostgreSQL's LSN, written
/// `16/B374D848`). Positions are ordered: a later write has a greater one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position(u64);

impl Position {
    /// Reads `16/B374D848`. `None` for anything else: a position can come
    /// from a client.
    pub fn parse(text: &str) -> Option<Position> {
        let (high, low) = text.trim().split_once('/')?;
        let part = |hex: &str| match hex.len() {
            1..=8 => u32::from_str_radix(hex, 16).ok(),
            _ => None,
        };
        Some(Position(
            u64::from(part(high)?) << 32 | u64::from(part(low)?),
        ))
    }
}

impl fmt::Display for Position {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:X}/{:X}", self.0 >> 32, self.0 & 0xFFFF_FFFF)
    }
}

/// The servers of one database. Cheap to clone.
#[derive(Clone)]
pub struct Cluster {
    primary: Db,
    replicas: Vec<Db>,
    /// Replicas take turns.
    next: Arc<AtomicUsize>,
}

impl Cluster {
    /// A database with one server.
    pub fn new(primary: Db) -> Cluster {
        Cluster {
            primary,
            replicas: Vec::new(),
            next: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Adds a replica. It is only read: a write sent to it is refused
    /// before it reaches the server.
    ///
    /// # Panics
    ///
    /// When the primary is a test's pinned connection ([`Db::pinned`]):
    /// a replica, another connection, would not see what the test wrote.
    /// Such a test runs in a schema of its own (`#[zeste::test(schema)]`).
    #[allow(
        clippy::panic,
        reason = "a test's mistake, said when it builds its databases"
    )]
    pub fn replica(mut self, replica: Db) -> Cluster {
        if self.primary.is_pinned() {
            panic!(
                "a replica of a pinned test's database would not see the rows the test \
                 writes (they are never committed): test replicas with \
                 #[zeste::test(schema)], a schema of the test's own"
            );
        }
        self.replicas
            .push(replica.named(self.primary.database()).read_only());
        self
    }

    /// Calls the database `name`: the models that are in it say so
    /// (`#[model(database = "…")]`).
    pub fn named(self, name: &str) -> Cluster {
        Cluster {
            primary: self.primary.named(name),
            replicas: self.replicas.iter().map(|r| r.named(name)).collect(),
            next: self.next,
        }
    }

    /// A database the application never writes.
    pub fn read_only(self) -> Cluster {
        Cluster {
            primary: self.primary.read_only(),
            ..self
        }
    }

    /// The server that is written. It can always be read too.
    pub fn primary(&self) -> &Db {
        &self.primary
    }

    /// Every server: the primary, then the replicas.
    pub fn servers(&self) -> impl Iterator<Item = &Db> {
        std::iter::once(&self.primary).chain(&self.replicas)
    }

    /// Whether it has a replica to read from.
    pub fn has_replicas(&self) -> bool {
        !self.replicas.is_empty()
    }

    /// How many replicas it has.
    pub fn replica_count(&self) -> usize {
        self.replicas.len()
    }

    /// How far the primary's log has got: what a write leaves behind for
    /// the reads that follow it.
    pub async fn position(&self) -> Result<Position, Error> {
        let rows: Vec<(String,)> = self
            .primary
            .query_sql(
                "SELECT CAST(CASE WHEN pg_is_in_recovery() THEN pg_last_wal_replay_lsn() \
                 ELSE pg_current_wal_lsn() END AS text)",
                &[],
            )
            .await?;
        rows.first()
            .and_then(|row| Position::parse(&row.0))
            .ok_or_else(|| Error::Config("the primary did not give its log position".to_owned()))
    }

    /// Has this replica replayed the log up to `position`?
    async fn has_reached(replica: &Db, position: Position) -> Result<bool, Error> {
        // A server that is not a replica (a test, a single server used
        // twice) is where its own log is.
        let rows: Vec<(bool,)> = replica
            .query_sql(
                "SELECT COALESCE(pg_last_wal_replay_lsn(), pg_current_wal_lsn()) \
                 >= CAST(CAST($1 AS text) AS pg_lsn)",
                &[Value::Text(position.to_string())],
            )
            .await?;
        Ok(rows.first().is_some_and(|row| row.0))
    }

    /// Where to read. Without `after`, any replica. With it, a replica
    /// only if it has caught up with that position, and the primary
    /// otherwise: also when the replica cannot be asked.
    pub async fn reader(&self, after: Option<Position>) -> Db {
        if self.replicas.is_empty() {
            return self.primary.clone();
        }
        let turn = self.next.fetch_add(1, Ordering::Relaxed) % self.replicas.len();
        let replica = &self.replicas[turn];
        match after {
            None => replica.clone(),
            Some(position) => match Self::has_reached(replica, position).await {
                Ok(true) => replica.clone(),
                _ => self.primary.clone(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_are_read_written_and_ordered() {
        let position = Position::parse("16/B374D848").unwrap();
        assert_eq!(position.to_string(), "16/B374D848");
        assert!(Position::parse("16/B374D849").unwrap() > position);
        assert!(Position::parse("17/0").unwrap() > position);
        assert_eq!(Position::parse("0/A").unwrap().to_string(), "0/A");
        for wrong in [
            "",
            "16",
            "16/",
            "/1",
            "x/1",
            "1/123456789",
            "1/2/3",
            "1; DROP",
        ] {
            assert_eq!(Position::parse(wrong), None, "{wrong}");
        }
    }
}
