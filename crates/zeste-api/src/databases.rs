//! The databases of an application.
//!
//! An application has a default database and, sometimes, others, each
//! under a name. Each is a [`Cluster`]: a primary and its replicas. A
//! model says which database it is in (`#[model(database = "…")]`), and a
//! query on it sent anywhere else is refused.
//!
//! This also remembers, per user, the position of their last write, for as
//! long as a replica has not caught up with it: their reads go to the
//! primary until then. The memory is this process's own. Several processes
//! behind a load balancer do not share it: the client then sends back the
//! position a write answered with (see `AppState::enter`).

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use zeste_db::locks::Held as _;

use zeste_db::{Cluster, Db, Position};
use zeste_query::DEFAULT_DATABASE;

use crate::error::ApiError;

/// Cheap to clone.
#[derive(Clone)]
pub struct Databases {
    clusters: Arc<BTreeMap<String, Cluster>>,
    /// The last write of each user that a replica may not have yet.
    recent: Arc<Mutex<HashMap<zeste_query::UserKey, Position>>>,
}

/// How a request reads.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Reads {
    /// The request writes: everything on the primaries.
    Primary,
    /// The request only reads: replicas, once they have this position.
    Replica(Option<Position>),
}

impl Databases {
    /// One database on one server.
    pub fn new(db: Db) -> Databases {
        Self::of(Cluster::new(db))
    }

    /// The default database.
    pub fn of(default: Cluster) -> Databases {
        Databases {
            clusters: Arc::new(BTreeMap::from([(
                DEFAULT_DATABASE.to_owned(),
                default.named(DEFAULT_DATABASE),
            )])),
            recent: Arc::default(),
        }
    }

    /// Adds a database under a name: the one its models give
    /// (`#[model(database = "…")]`).
    ///
    /// # Panics
    ///
    /// When the default database is a test's pinned connection and this
    /// one is another connection: it would not see what the test wrote.
    /// Such a test runs in a schema of its own (`#[zeste::test(schema)]`);
    /// the same pinned `Db` under another name is accepted.
    #[allow(
        clippy::panic,
        reason = "a test's mistake, said when it builds its databases"
    )]
    pub fn with(self, name: &str, cluster: Cluster) -> Databases {
        let default = self.default().primary();
        if (default.is_pinned() || cluster.primary().is_pinned())
            && !default.same_connections(cluster.primary())
        {
            panic!(
                "the database `{name}` and the default one are not the same connection, and \
                 one of them is a pinned test's: a second connection would not see what the \
                 test writes; test several databases with #[zeste::test(schema)]"
            );
        }
        let mut clusters = (*self.clusters).clone();
        clusters.insert(name.to_owned(), cluster.named(name));
        Databases {
            clusters: Arc::new(clusters),
            recent: self.recent,
        }
    }

    /// Every database, by name.
    pub fn clusters(&self) -> impl Iterator<Item = (&str, &Cluster)> {
        self.clusters
            .iter()
            .map(|(name, cluster)| (name.as_str(), cluster))
    }

    /// The default database (`default`): the one of the models that name
    /// none (`#[model(database = …)]`).
    pub fn default(&self) -> &Cluster {
        &self.clusters[DEFAULT_DATABASE]
    }

    /// The databases these tables' models name (`#[model(database = "…")]`)
    /// that are not here, each with its tables: a request on one of them
    /// could only fail. Said when the application starts.
    pub fn missing(&self, tables: &[zeste_query::Table]) -> Vec<String> {
        let mut absent: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for table in tables {
            if !self.clusters.contains_key(table.database) {
                absent.entry(table.database).or_default().push(table.name);
            }
        }
        let known: Vec<&str> = self.clusters.keys().map(String::as_str).collect();
        absent
            .into_iter()
            .map(|(database, tables)| {
                format!(
                    "the models of {} are in the database `{database}`, and the application \
                     was given none of that name (given: {}): add it with \
                     `Databases::with(\"{database}\", …)`, or correct `#[model(database = …)]`",
                    tables.join(", "),
                    known.join(", "),
                )
            })
            .collect()
    }

    /// The database `name`: a 500 when the application has none of that name.
    pub fn cluster(&self, name: &str) -> Result<&Cluster, ApiError> {
        self.clusters
            .get(name)
            .ok_or_else(|| ApiError::Internal(format!("no database is named `{name}`")))
    }

    pub(crate) fn wrote(&self, user: zeste_query::UserKey) -> Option<Position> {
        self.recent.held().get(&user).copied()
    }

    pub(crate) fn record(&self, user: zeste_query::UserKey, position: Position) {
        let mut recent = self.recent.held();
        let last = recent.entry(user).or_insert(position);
        *last = (*last).max(position);
    }

    /// The only replica has `position`: every write up to it is
    /// forgotten, anyone's. With several replicas nothing is forgotten:
    /// one of them having caught up says nothing of the next one a read is
    /// sent to. The entries stay, one small one per user who ever wrote,
    /// and each read checks the replica it is given.
    pub(crate) fn caught_up(&self, position: Position) {
        if self.default().replica_count() != 1 {
            return;
        }
        self.recent.held().retain(|_, wrote| *wrote > position);
    }
}
