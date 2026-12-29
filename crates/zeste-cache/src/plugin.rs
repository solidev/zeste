//! The cache in the application: its hook around the calls (answers kept,
//! a write's answer held until what it made stale is), its observer of
//! committed writes, the throttle's counters in its store, and its
//! installation (options, health, the `cache-clear` command).

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde_json::json;

use super::Cache;
use zeste::api::{Answer, Around, BoxFuture, Call, Next, Plugin, Setup};
use zeste::db::observe::Observe;

struct Hook(Cache);

impl Around for Hook {
    fn around<'a>(&'a self, call: &'a Call<'a>, next: Next<'a>) -> BoxFuture<'a, Answer> {
        Box::pin(async move {
            // An export (xlsx, CSV) is not kept: the key does not hold the
            // format `Accept` asks for.
            // A request the throttle refused is not answered from the
            // cache: its 429 comes from further in.
            if call.operation.may_be_kept()
                && !call.throttled()
                && call.export_format().is_none()
                && let Some(config) = self.0.config_of(call)
            {
                return self.0.cached(call, next, config).await;
            }
            let answer = next.run(call).await;
            // What the write made stale is stale before its answer is sent:
            // the client's next read must not get the old one.
            if call.operation.writes() {
                self.0.settled().await;
            }
            answer
        })
    }
}

impl Observe for Cache {
    fn committed(&self, database: &str, tables: &[&'static str]) {
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        self.inner.pending.fetch_add(1, Ordering::SeqCst);
        let (cache, database, tables) = (self.clone(), database.to_owned(), tables.to_vec());
        runtime.spawn(async move {
            for table in tables {
                cache.raise(&database, table).await;
            }
            cache.inner.pending.fetch_sub(1, Ordering::SeqCst);
            cache.inner.done.notify_waiters();
        });
    }
}

/// The cache's generations of tables, for what keeps something read from
/// them (zeste-auth's identities).
impl zeste::api::Generations for Cache {
    fn read<'a>(&'a self, database: &'a str, tables: &'a [String]) -> BoxFuture<'a, Vec<String>> {
        Box::pin(async move {
            let keys: Vec<String> = std::iter::once(self.key("epoch"))
                .chain(
                    tables
                        .iter()
                        .map(|t| self.key(&format!("g:{database}:{t}"))),
                )
                .collect();
            let values = self.inner.store.get_many(&keys).await;
            let text = |v: &Option<Vec<u8>>| {
                v.as_deref()
                    .and_then(|v| std::str::from_utf8(v).ok())
                    .unwrap_or("0")
                    .to_owned()
            };
            // The epoch (`cache-clear`) beside each table's.
            let epoch = text(&values[0]);
            values[1..]
                .iter()
                .map(|v| format!("{epoch}.{}", text(v)))
                .collect()
        })
    }
}

/// The cache's store as the throttle's counters, its keys under the
/// cache's prefix.
struct StoreCounters(Cache);

impl zeste::api::throttle::Counters for StoreCounters {
    fn hit<'a>(
        &'a self,
        current: &'a str,
        previous: &'a str,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<(u64, u64), String>> {
        Box::pin(async move {
            let (current, previous) = (self.0.key(current), self.0.key(previous));
            self.0.inner.store.hit(&current, &previous, ttl).await
        })
    }

    fn take_back<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move { self.0.inner.store.take_back(&self.0.key(key)).await })
    }
}

impl Plugin for Cache {
    fn install(self, setup: &mut Setup<'_>) {
        use zeste::api::plugin::OptionKind;
        let store = self.inner.store.clone();
        // The throttle counts in this store: in Redis, every process
        // shares its counters.
        setup.service(zeste::api::throttle::SharedCounters(Arc::new(
            StoreCounters(self.clone()),
        )));
        setup
            .variables(&["ZESTE_CACHE_URL"])
            .option(
                "cache_ttl",
                OptionKind::Int,
                "how long the answers are kept, in seconds",
            )
            .option(
                "cache_by",
                OptionKind::OneOf(&super::By::NAMES),
                "who shares a kept answer: user (the default), groups, mode, everyone",
            )
            .option(
                "cache_by_checked",
                OptionKind::Bool,
                "a shared answer checked to be the same for all who share it: no warning of \
                 its objects' grants",
            );
        setup
            .service(self.clone())
            .service(zeste::api::TableGenerations(Arc::new(self.clone())))
            .around(Hook(self.clone()))
            .observe(Arc::new(self.clone()))
            .warnings({
                let cache = self.clone();
                move |app| cache.warnings(app)
            })
            .health("cache", move |_| {
                let store = store.clone();
                async move { store.check().await }
            })
            .describe(|document| document.on_kept_reads(no_cache_parameter()));
        let cache = self;
        setup.command(
            "cache-clear",
            "make every answer the cache keeps stale",
            move |_: zeste::api::CommandInput| {
                let cache = cache.clone();
                async move {
                    cache.clear().await;
                    println!("The cache's answers are stale.");
                    Ok(())
                }
            },
        );
    }
}

/// `no_cache`, documented on every read the cache may keep.
fn no_cache_parameter() -> zeste::api::openapi::Parameter {
    zeste::api::openapi::Parameter::new("no_cache", json!({ "type": "string" })).described(
        "Any value: an answer read from the database, not the cache's, \
         which takes its place in the cache. Also `nocache`, or the \
         header `Cache-Control: no-cache`. Nothing when the cache does \
         not keep this read.",
    )
}
