//! A request's identity kept a few seconds, per user, in the process's
//! memory (`Auth::cache_identity`).
//!
//! An entry is used while it is younger than the time to live **and** no
//! write zeste committed since it was built touched a table it was built
//! from. Those tables are not listed by anyone: the build runs on a
//! recording `Db` ([`Db::recording`]), and the tables its statements name
//! are the entry's, with the user model's and those the application adds
//! (`identity_reads`). Their generations (`generations.rs`) are the cache
//! plugin's when the application has it (a write in any process sharing
//! its store makes the entry stale), the process's own otherwise.
//!
//! Concurrency: one build per user at once (a per-user lock, `tokio`'s,
//! held across the build only): the requests that wait find the entry. A
//! failed build is not kept. The generations are read before the build:
//! a write committed while it runs makes the entry stale at its first use.

mod generations;
mod options;

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use zeste::api::{ApiError, Identity};
use zeste::db::locks::Held as _;
use zeste::prelude::*;

pub(crate) use generations::Source;

/// How the identities are kept: what `Auth::cache_identity` and its
/// neighbours set.
#[derive(Clone)]
pub(crate) struct Settings {
    /// How long an entry is used at most; `None`: nothing is kept.
    pub(crate) ttl: Option<Duration>,
    /// The most entries kept.
    pub(crate) capacity: usize,
    /// Tables the application's hook reads that its statements do not name.
    pub(crate) reads: Vec<String>,
    /// Kept in a test's pinned transaction too.
    pub(crate) in_tests: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            ttl: None,
            capacity: 10_000,
            reads: Vec::new(),
            in_tests: false,
        }
    }
}

/// One user's identity, and what tells it stale.
struct Entry {
    identity: Identity,
    built: Instant,
    database: String,
    tables: Vec<String>,
    generations: Vec<String>,
}

#[derive(Default)]
struct Map {
    entries: HashMap<zeste::query::UserKey, Entry>,
    /// One build per user at once.
    building: HashMap<zeste::query::UserKey, Arc<tokio::sync::Mutex<()>>>,
}

/// The identities kept: a service of the plugin (`ctx.services.get::<
/// IdentityCache>()`) for code that changes what an identity is made of
/// outside zeste's writes.
pub struct IdentityCache {
    settings: Settings,
    map: Mutex<Map>,
    source: Source,
    /// The tables builds have read so far: their generations are read
    /// before a build, which cannot know its own yet.
    seen: Mutex<BTreeSet<String>>,
    /// The application's hook ran a statement whose tables zeste cannot
    /// tell: said once.
    warned: AtomicBool,
}

impl IdentityCache {
    pub(crate) fn new(settings: Settings, user_table: &str) -> IdentityCache {
        let mut seen: BTreeSet<String> = settings.reads.iter().cloned().collect();
        seen.insert(user_table.to_owned());
        IdentityCache {
            settings,
            map: Mutex::default(),
            source: Source::default(),
            seen: Mutex::new(seen),
            warned: AtomicBool::new(false),
        }
    }

    /// Forgets the identity of `user`: its next request builds it again.
    pub fn forget(&self, user: impl Into<zeste::query::UserKey>) {
        let user = user.into();
        self.map.held().entries.remove(&user);
    }

    /// Forgets every identity.
    pub fn clear(&self) {
        self.map.held().entries.clear();
    }

    /// The generations' source: what the plugin's observer raises, and
    /// what the application's shared generations replace.
    pub(crate) fn source(&self) -> &Source {
        &self.source
    }

    /// Is anything kept for a request on `db`? Not in a test's pinned
    /// transaction, unless told.
    pub(crate) fn applies(&self, db: &Db) -> bool {
        self.settings.ttl.is_some() && (self.settings.in_tests || !db.is_pinned())
    }

    /// The identity of `user`: the one kept when it is fresh, else built by
    /// `build` (one build per user at once) and kept.
    pub(crate) async fn get_or_build(
        &self,
        db: &Db,
        user: zeste::query::UserKey,
        build: impl AsyncFnOnce(&Db) -> Result<Identity, ApiError>,
    ) -> Result<Identity, ApiError> {
        if let Some(identity) = self.fresh(db, user).await {
            return Ok(identity);
        }
        let lock = self.map.held().building.entry(user).or_default().clone();
        let _building = lock.lock().await;
        // Built while this request waited.
        if let Some(identity) = self.fresh(db, user).await {
            return Ok(identity);
        }
        let before: Vec<String> = self.seen.held().iter().cloned().collect();
        let generations = self.source.read(db.database(), &before).await;
        let (recording_db, recording) = db.recording();
        let identity = build(&recording_db).await?;
        self.keep(
            db,
            user,
            identity.clone(),
            &recording,
            (before, generations),
        )
        .await;
        Ok(identity)
    }

    /// The identity kept for `user`, if it is younger than the time to
    /// live and none of its tables was written to since.
    async fn fresh(&self, db: &Db, user: zeste::query::UserKey) -> Option<Identity> {
        let ttl = self.settings.ttl?;
        let (identity, tables, generations) = {
            let mut map = self.map.held();
            let entry = map.entries.get(&user)?;
            if entry.built.elapsed() > ttl || entry.database != db.database() {
                map.entries.remove(&user);
                return None;
            }
            let entry = map.entries.get(&user)?;
            let kept = (entry.tables.clone(), entry.generations.clone());
            (entry.identity.clone(), kept.0, kept.1)
        };
        let now = self.source.read(db.database(), &tables).await;
        (now == generations).then_some(identity)
    }

    /// Keeps what a build made, with the tables it read and their
    /// generations from before it (a table seen for the first time: read
    /// after, the one moment a write could be missed until the time to
    /// live).
    async fn keep(
        &self,
        db: &Db,
        user: zeste::query::UserKey,
        identity: Identity,
        recording: &zeste::db::Recording,
        (before, generations): (Vec<String>, Vec<String>),
    ) {
        let mut tables = recording.tables();
        tables.extend(self.settings.reads.iter().cloned());
        tables.sort();
        tables.dedup();
        self.warn_unknown(recording);
        let new: Vec<String> = tables
            .iter()
            .filter(|t| !before.contains(t))
            .cloned()
            .collect();
        let late = self.source.read(db.database(), &new).await;
        self.seen.held().extend(new.iter().cloned());
        let generation = |table: &String| match before.iter().position(|t| t == table) {
            Some(at) => generations[at].clone(),
            None => late[new.iter().position(|t| t == table).unwrap_or(0)].clone(),
        };
        let entry = Entry {
            identity,
            built: Instant::now(),
            database: db.database().to_owned(),
            generations: tables.iter().map(generation).collect(),
            tables,
        };
        let mut map = self.map.held();
        self.make_room(&mut map);
        map.entries.insert(user, entry);
        map.building.retain(|_, lock| Arc::strong_count(lock) > 1);
    }

    /// A full map drops its entries past their time, then its oldest.
    fn make_room(&self, map: &mut Map) {
        if map.entries.len() < self.settings.capacity {
            return;
        }
        if let Some(ttl) = self.settings.ttl {
            map.entries.retain(|_, e| e.built.elapsed() <= ttl);
        }
        while map.entries.len() >= self.settings.capacity {
            let oldest = map
                .entries
                .iter()
                .min_by_key(|(_, e)| e.built)
                .map(|(k, _)| *k);
            match oldest {
                Some(key) => map.entries.remove(&key),
                None => break,
            };
        }
    }

    /// A statement of the build whose tables cannot be told (no `FROM`):
    /// said once, the time to live being then its only bound.
    fn warn_unknown(&self, recording: &zeste::db::Recording) {
        if !self.settings.reads.is_empty() || self.warned.load(Ordering::Relaxed) {
            return;
        }
        let unknown = recording
            .statements()
            .iter()
            .any(|sql| zeste::db::Recording::tables_of(sql).is_empty());
        if unknown && !self.warned.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                target: "zeste::auth",
                "the identity hook ran SQL whose tables zeste cannot tell: name them with \
                 `identity_reads`, or its identities change only with the time to live"
            );
        }
    }
}

#[cfg(test)]
mod tests;
