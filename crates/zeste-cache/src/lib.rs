//! A cache (feature `cache`; Redis with `cache-redis`).
//!
//! ```ignore
//! # // from: examples/services/src/lib.rs#cache
//! // The articles' answers, kept a minute.
//! .with(
//!     zeste::cache::Cache::memory()
//!         .resource::<articles::ArticleResource>(Duration::from_secs(60)),
//! )
//! ```
//!
//! Two parts.
//!
//! **A store, for code**: [`Cache::get`], [`Cache::set`], their JSON forms,
//! [`Cache::get_or_set`]. In memory ([`Cache::memory`]: one process, the
//! tests), or in Redis ([`Cache::redis`]: shared by the processes).
//!
//! **The answers of resources**, for those it is told: their lists and
//! retrieves are kept, and sent again without reading the database.
//!
//! - **Per user**: an entry is for the user who asked, and their rights
//!   (staff, superuser, groups: a change makes their entries unreachable
//!   at once), unless the resource says who shares its entries ([`By`]:
//!   [`Cache::resource_by`], or the option `cache_by = "groups"`): per
//!   groups, per rule, everyone, a key of the application's. The cache
//!   does not know what the resource reads: a shared key on an answer that
//!   depends on the user leaks it. The rule is asked first: a shared entry
//!   is never sent to a user it refuses.
//! - **Made stale by a write to a table it read**: the tables of its
//!   output ([`Serializer::tables`](zeste::api::Serializer::tables)), told
//!   by the statement observer when a write is committed, whoever wrote
//!   (another resource, a hook, a job of the process). A rolled-back write
//!   changes nothing. Each table has a generation in the store, raised on
//!   a write; an entry's key holds the generations of its tables, so that
//!   a raise makes every entry that read the table unreachable, in every
//!   process sharing the store.
//! - **In the request's languages**: `ctx.langs()` is in the key.
//! - **Not seen**: a write by another program. The time to live bounds it;
//!   `cache-clear` (a command) and [`Cache::clear`] make every entry
//!   stale.
//! - **Reading after writing**: an answer read on a replica within
//!   [`Cache::replica_lag`] (5 s by default) of a write to one of its
//!   tables is sent, not kept: the replica may not have the write yet, and
//!   would put the old rows back for everyone.
//! - **`ETag` and 304**: the answer carries an `ETag`; a request that sends
//!   it back (`If-None-Match`) is answered 304, with no body. Also
//!   `Last-Modified`, `Cache-Control: no-cache, must-revalidate` (a client
//!   always asks again, and gets a 304 when nothing changed) and `Vary:
//!   Authorization, Cookie, Accept-Language`. [`ETags`] gives the same
//!   headers and 304s to every list, retrieve and `cached` action, without
//!   keeping anything.
//! - **Actions**: a GET action that says `cached` (`#[action(GET,
//!   cached)]`) is kept as a list is, under its own name; no other is.
//! - **A fresh answer**: `Cache-Control: no-cache` (or `Pragma`), or
//!   `?no_cache=…` / `?nocache=…` ([`FRESH_PARAMS`]): read from the
//!   database, and kept in place of the old one (`x-zeste-cache: refresh`).
//!   The parameter is not in the key.
//!
//! A resource is told in the application ([`Cache::resource`]) or on itself,
//! `#[resource(options(cache_ttl = 60))]` (seconds), with `cache_by =
//! "…"` for who shares them. The application's setting wins.
//!
//! This file holds [`Cache`], its settings and its store for code; the rest:
//!
//! - `by.rs`: [`By`], who shares an entry, and its part of the key;
//! - `store.rs`: the [`Store`] trait and [`Memory`];
//! - `redis_store.rs`: [`Redis`] (feature `cache-redis`);
//! - `cached.rs`: the answers of resources kept, their key and their headers;
//! - `plugin.rs`: the hook, the observer of writes, the throttle's counters,
//!   the installation;
//! - `etags.rs`: [`ETags`], the headers without the keeping.

// What the derives write, `::zeste::…`, is zeste's core: this crate is a
// plugin outside it (the book, "Plugins").
extern crate zeste_core as zeste;

use std::any::TypeId;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::sync::Notify;

use cached::now_ms;
use zeste::api::Call;

mod by;
mod cached;
mod etags;
mod flight;
mod plugin;
#[cfg(feature = "redis")]
mod redis_store;
mod store;
mod warnings;

pub use by::{By, KeyFn};
pub use cached::FRESH_PARAMS;
/// A kept answer's hash, as the pages keep theirs (zeste-pages).
#[doc(hidden)]
pub use cached::hash as cached_hash;
pub use etags::ETags;
pub use flight::Flight;
#[cfg(feature = "redis")]
pub use redis_store::Redis;
pub use store::{Memory, Store};

/// The name a tag is kept under, beside the tables: `tag:` and the tag,
/// without what an entry's list of tables or a statement would cut.
#[doc(hidden)]
pub fn tag_table(tag: &str) -> String {
    let clean: String = tag
        .chars()
        .map(|c| match c {
            ',' | '\n' | '"' | '.' => '_',
            c => c,
        })
        .collect();
    format!("tag:{clean}")
}

/// How the answers of one resource are kept.
#[derive(Debug, Clone)]
pub struct Config {
    /// How long an answer is kept.
    pub ttl: Duration,
    /// Who shares an entry: the user, by default.
    pub by: By,
    /// The application checked that a shared answer is the same for all
    /// who share it, though the resource's objects have grants: `zeste
    /// check` does not warn of it (the option `cache_by_checked = true`).
    pub checked: bool,
}

/// The cache plugin: see the [module](self).
#[derive(Clone)]
pub struct Cache {
    inner: Arc<Inner>,
}

struct Inner {
    store: Arc<dyn Store>,
    prefix: String,
    resources: Vec<(TypeId, Config)>,
    lag: Duration,
    /// Raises of generations not yet done: a write's answer waits for them.
    pending: AtomicUsize,
    done: Notify,
    /// The keys being made ([`Cache::one_at_once`]).
    flights: flight::Flights,
}

impl Cache {
    /// In the process's memory, up to 10,000 values.
    pub fn memory() -> Cache {
        Cache::with_store(Memory::new(10_000))
    }

    /// In Redis, at `url` (`redis://host:port/db`).
    #[cfg(feature = "redis")]
    pub fn redis(url: &str) -> Result<Cache, String> {
        Ok(Cache::with_store(Redis::new(url)?))
    }

    /// `ZESTE_CACHE_URL` (`redis://…`) when it is set and zeste is built with
    /// `cache-redis`; in memory otherwise.
    pub fn from_env() -> Result<Cache, String> {
        // A variable set to nothing, or to spaces, is one not set.
        match zeste::db::settings::text("ZESTE_CACHE_URL") {
            #[cfg(feature = "redis")]
            Some(url) if url.starts_with("redis") => Cache::redis(&url),
            Some(url) if url != "memory" => Err(format!(
                "ZESTE_CACHE_URL={url}: zeste reads `memory`, or `redis://…` with the cache-redis feature"
            )),
            _ => Ok(Cache::memory()),
        }
    }

    /// In `store`: a [`Store`] of the application's own. The keys start with
    /// `zeste:`, and a replica may be 5 s late, until told otherwise.
    pub fn with_store(store: impl Store) -> Cache {
        Cache {
            inner: Arc::new(Inner {
                store: Arc::new(store),
                prefix: "zeste:".to_owned(),
                resources: Vec::new(),
                lag: Duration::from_secs(5),
                pending: AtomicUsize::new(0),
                done: Notify::new(),
                flights: flight::Flights::default(),
            }),
        }
    }

    #[allow(
        clippy::expect_used,
        reason = "a mistake of the application's start, said in words at the first run of anything"
    )]
    fn change(mut self, f: impl FnOnce(&mut Inner)) -> Cache {
        f(Arc::get_mut(&mut self.inner).expect("a Cache was cloned or installed before this setting: call the builder methods first, then clone it or give it to the application"));
        self
    }

    /// Keeps the answers of `R` for `ttl`, per user.
    pub fn resource<R: zeste::api::Host>(self, ttl: Duration) -> Cache {
        self.resource_by::<R>(ttl, By::User)
    }

    /// Keeps the answers of `R` for `ttl`, shared as `by` says: per
    /// groups, per rule, for everyone, by a key of the application's
    /// ([`By::custom`]). The answers must depend on nothing else: the
    /// cache does not know what the resource reads.
    pub fn resource_by<R: zeste::api::Host>(self, ttl: Duration, by: By) -> Cache {
        self.config::<R>(Config {
            ttl,
            by,
            checked: false,
        })
    }

    /// Keeps the answers of `R` as `config` says: what [`Cache::resource`]
    /// and [`Cache::resource_by`] set.
    pub fn config<R: zeste::api::Host>(self, config: Config) -> Cache {
        self.change(|inner| inner.resources.push((TypeId::of::<R>(), config)))
    }

    /// The keys of the store start with `prefix` (`zeste:` by default): for
    /// several applications in one Redis.
    pub fn prefix(self, prefix: &str) -> Cache {
        self.change(|inner| inner.prefix = prefix.to_owned())
    }

    /// How late a replica can be: see the [module](self).
    pub fn replica_lag(self, lag: Duration) -> Cache {
        self.change(|inner| inner.lag = lag)
    }

    /// A key of the store: `name` after the prefix.
    fn key(&self, name: &str) -> String {
        format!("{}{name}", self.inner.prefix)
    }

    /// A value of the application's.
    pub async fn get(&self, key: &str) -> Option<Vec<u8>> {
        self.inner.store.get(&self.key(&format!("v:{key}"))).await
    }

    /// Keeps a value of the application's under `key`, for `ttl`.
    pub async fn set(&self, key: &str, value: Vec<u8>, ttl: Duration) {
        self.inner
            .store
            .set(&self.key(&format!("v:{key}")), value, ttl)
            .await
    }

    /// Forgets the application's value `key`.
    pub async fn remove(&self, key: &str) {
        self.inner
            .store
            .remove(&self.key(&format!("v:{key}")))
            .await
    }

    /// The value of `key` read as JSON; `None` when it is not there or
    /// does not read as a `T`.
    pub async fn get_json<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        serde_json::from_slice(&self.get(key).await?).ok()
    }

    /// Keeps `value` as JSON under `key`, for `ttl`; a value that does not
    /// serialize is not kept.
    pub async fn set_json<T: Serialize>(&self, key: &str, value: &T, ttl: Duration) {
        if let Ok(bytes) = serde_json::to_vec(value) {
            self.set(key, bytes, ttl).await;
        }
    }

    /// The value of `key`, or the one `make` makes, kept for `ttl`.
    pub async fn get_or_set<T, E, F>(&self, key: &str, ttl: Duration, make: F) -> Result<T, E>
    where
        T: Serialize + DeserializeOwned,
        F: AsyncFnOnce() -> Result<T, E>,
    {
        if let Some(value) = self.get_json(key).await {
            return Ok(value);
        }
        let value = make().await?;
        self.set_json(key, &value, ttl).await;
        Ok(value)
    }

    /// Makes every kept answer stale.
    pub async fn clear(&self) {
        self.inner.store.incr(&self.key("epoch")).await;
    }

    /// Makes the answers that read `table` stale, as a write to it does:
    /// after a write zeste does not see (raw SQL in another program).
    pub async fn clear_table(&self, database: &str, table: &str) {
        self.raise(database, table).await;
    }

    /// Makes stale what was kept with the tag `tag` (a fragment's
    /// `tag` (`zeste::pages::FragmentCall::tag`)): what no table tells
    /// (`"producer:12"`, after a change zeste does not see).
    pub async fn touch(&self, tag: &str) {
        self.raise(zeste::query::DEFAULT_DATABASE, &tag_table(tag))
            .await;
    }

    /// Raises the generation of `table` and notes when it was written to,
    /// kept for the replica's lag (a second at least).
    async fn raise(&self, database: &str, table: &str) {
        let store = &self.inner.store;
        store
            .incr(&self.key(&format!("g:{database}:{table}")))
            .await;
        store
            .set(
                &self.key(&format!("w:{database}:{table}")),
                now_ms().to_string().into_bytes(),
                self.inner.lag.max(Duration::from_secs(1)),
            )
            .await;
    }

    /// Waits until the raises of committed writes are done.
    pub(crate) async fn settled(&self) {
        let deadline = Instant::now() + Duration::from_secs(2);
        while self.inner.pending.load(Ordering::SeqCst) > 0 && Instant::now() < deadline {
            let _ =
                tokio::time::timeout(Duration::from_millis(50), self.inner.done.notified()).await;
        }
    }

    /// How the answers of the call's resource are kept: the application's
    /// setting, else the resource's options; `None` when they are not.
    fn config_of(&self, call: &Call<'_>) -> Option<Config> {
        self.config_of_served(call.served)
    }

    /// The same, of a resource.
    fn config_of_served(&self, served: &dyn zeste::api::serve::Served) -> Option<Config> {
        if let Some((_, config)) = self
            .inner
            .resources
            .iter()
            .find(|(id, _)| *id == served.type_id())
        {
            return Some(config.clone());
        }
        let option = |name| zeste::api::resource::option(served.options(), name);
        let ttl = option("cache_ttl")?.as_int()?;
        // A name `zeste check` does not know is reported there; here, the
        // user's (the safe one).
        let by = option("cache_by")
            .and_then(|v| v.as_str())
            .and_then(By::named)
            .unwrap_or_default();
        let checked = option("cache_by_checked").and_then(|v| v.as_bool());
        Some(Config {
            ttl: Duration::from_secs(u64::try_from(ttl).ok()?),
            by,
            checked: checked.unwrap_or(false),
        })
    }
}
