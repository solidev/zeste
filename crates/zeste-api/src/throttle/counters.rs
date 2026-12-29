//! Where the requests are counted: [`Counters`], a store of fixed windows
//! (the cache plugin's, in Redis, when the application has one), and
//! [`MemoryCounters`], this process's own.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use zeste_db::locks::Held as _;

use crate::auth::BoxFuture;

/// Where the throttle counts: two fixed windows per key, the current
/// raised and the previous read, in one round trip.
pub trait Counters: Send + Sync + 'static {
    /// Raises `current` by one (it expires after `ttl`) and reads
    /// `previous`: their values, `current` raised.
    fn hit<'a>(
        &'a self,
        current: &'a str,
        previous: &'a str,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<(u64, u64), String>>;

    /// Takes back one from `key`: a request refused is not counted.
    fn take_back<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<(), String>>;
}

/// The counters of a plugin's store (the cache's: in Redis, shared by
/// every process), which the throttle counts in when the application has
/// it: a service of the application.
#[derive(Clone)]
pub struct SharedCounters(pub Arc<dyn Counters>);

/// Counters in this process's memory: the throttle's own when the
/// application has no cache.
#[derive(Default)]
pub struct MemoryCounters {
    values: Mutex<HashMap<String, (u64, Instant)>>,
}

impl MemoryCounters {
    /// Empty counters.
    pub fn new() -> MemoryCounters {
        MemoryCounters::default()
    }

    /// The same, synchronously: what a store in memory of another crate
    /// (the cache's) answers with.
    pub fn hit_now(&self, current: &str, previous: &str, ttl: Duration) -> (u64, u64) {
        let now = Instant::now();
        let mut values = self.values.held();
        if values.len() > 100_000 {
            values.retain(|_, (_, expires)| *expires > now);
        }
        let read = |values: &HashMap<String, (u64, Instant)>, key: &str| match values.get(key) {
            Some((count, expires)) if *expires > now => *count,
            _ => 0,
        };
        let raised = read(&values, current) + 1;
        values.insert(current.to_owned(), (raised, now + ttl));
        (raised, read(&values, previous))
    }

    /// Takes a request back from the window `key`, synchronously.
    pub fn take_back_now(&self, key: &str) {
        if let Some((count, _)) = self.values.held().get_mut(key) {
            *count = count.saturating_sub(1);
        }
    }
}

impl Counters for MemoryCounters {
    fn hit<'a>(
        &'a self,
        current: &'a str,
        previous: &'a str,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<(u64, u64), String>> {
        Box::pin(async move { Ok(self.hit_now(current, previous, ttl)) })
    }

    fn take_back<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.take_back_now(key);
            Ok(())
        })
    }
}
