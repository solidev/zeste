//! Where the cache keeps its values: the [`Store`] trait, and [`Memory`],
//! the store of one process (the tests, a single server).
//!
//! [`Cache`](super::Cache) prefixes every key and reads only through a
//! store; [`Redis`](super::Redis) (`redis_store.rs`) is the other one. A
//! store that fails answers as an empty one, but for the throttle's
//! counters, whose failure is said.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use zeste::db::locks::Held as _;

use zeste::api::BoxFuture;

/// Where the cache keeps its values. A store that fails answers as an
/// empty one: a cache never fails a request.
pub trait Store: Send + Sync + 'static {
    /// The value of `key`; `None` when it is not there, has expired, or the
    /// store fails.
    fn get<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Option<Vec<u8>>>;
    /// Keeps `value` under `key` for `ttl`.
    fn set<'a>(&'a self, key: &'a str, value: Vec<u8>, ttl: Duration) -> BoxFuture<'a, ()>;
    /// Forgets `key`.
    fn remove<'a>(&'a self, key: &'a str) -> BoxFuture<'a, ()>;
    /// Raises a counter that never expires; returns its new value.
    fn incr<'a>(&'a self, key: &'a str) -> BoxFuture<'a, i64>;
    /// The throttle's counters ([`zeste::api::throttle::Counters`]):
    /// raises `current` (which expires after `ttl`) and reads `previous`,
    /// in one round trip. Unlike the rest, a failure is said: the
    /// throttle lets the request through and warns.
    fn hit<'a>(
        &'a self,
        current: &'a str,
        previous: &'a str,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<(u64, u64), String>>;
    /// Takes back one from the throttle's counter `key`.
    fn take_back<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<(), String>>;
    /// Does the store answer? For `/ready` (the `health` plugin): a store
    /// that fails is otherwise read as an empty one.
    fn check(&self) -> BoxFuture<'_, Result<Option<String>, String>> {
        Box::pin(async { Ok(None) })
    }
    /// Several values at once.
    fn get_many<'a>(&'a self, keys: &'a [String]) -> BoxFuture<'a, Vec<Option<Vec<u8>>>> {
        Box::pin(async move {
            let mut values = Vec::with_capacity(keys.len());
            for key in keys {
                values.push(self.get(key).await);
            }
            values
        })
    }
}

/// A value, and when it expires (never, for a counter).
type Kept = (Vec<u8>, Option<Instant>);

/// A store in the process's memory, of at most `capacity` values.
pub struct Memory {
    values: Mutex<HashMap<String, Kept>>,
    capacity: usize,
}

impl Memory {
    /// A store of at most `capacity` values (1 at least): when it is full,
    /// the expired values go, then about half of those that expire (never a
    /// counter).
    pub fn new(capacity: usize) -> Memory {
        Memory {
            values: Mutex::new(HashMap::new()),
            capacity: capacity.max(1),
        }
    }

    fn get_now(&self, key: &str) -> Option<Vec<u8>> {
        let mut values = self.values.held();
        match values.get(key) {
            Some((_, Some(expires))) if *expires <= Instant::now() => {
                values.remove(key);
                None
            }
            Some((value, _)) => Some(value.clone()),
            None => None,
        }
    }

    fn set_now(&self, key: &str, value: Vec<u8>, expires: Option<Instant>) {
        let mut values = self.values.held();
        if values.len() >= self.capacity && !values.contains_key(key) {
            let now = Instant::now();
            values.retain(|_, (_, expires)| expires.is_none_or(|e| e > now));
            // Still full: drop entries that expire, never the counters.
            if values.len() >= self.capacity {
                let drop: Vec<String> = values
                    .iter()
                    .filter(|(_, (_, expires))| expires.is_some())
                    .take(self.capacity / 2 + 1)
                    .map(|(key, _)| key.clone())
                    .collect();
                for key in drop {
                    values.remove(&key);
                }
            }
        }
        values.insert(key.to_owned(), (value, expires));
    }
}

impl Store for Memory {
    fn get<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Option<Vec<u8>>> {
        Box::pin(async move { self.get_now(key) })
    }

    fn set<'a>(&'a self, key: &'a str, value: Vec<u8>, ttl: Duration) -> BoxFuture<'a, ()> {
        Box::pin(async move { self.set_now(key, value, Some(Instant::now() + ttl)) })
    }

    fn remove<'a>(&'a self, key: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            self.values.held().remove(key);
        })
    }

    fn incr<'a>(&'a self, key: &'a str) -> BoxFuture<'a, i64> {
        Box::pin(async move {
            let mut values = self.values.held();
            let next = values
                .get(key)
                .and_then(|(v, _)| std::str::from_utf8(v).ok()?.parse::<i64>().ok())
                .unwrap_or(0)
                + 1;
            values.insert(key.to_owned(), (next.to_string().into_bytes(), None));
            next
        })
    }

    fn hit<'a>(
        &'a self,
        current: &'a str,
        previous: &'a str,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<(u64, u64), String>> {
        Box::pin(async move {
            let count = |value: Option<Vec<u8>>| {
                value
                    .and_then(|v| std::str::from_utf8(&v).ok()?.parse::<u64>().ok())
                    .unwrap_or(0)
            };
            let raised = count(self.get_now(current)) + 1;
            self.set_now(
                current,
                raised.to_string().into_bytes(),
                Some(Instant::now() + ttl),
            );
            Ok((raised, count(self.get_now(previous))))
        })
    }

    fn take_back<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let mut values = self.values.held();
            if let Some((value, _)) = values.get_mut(key)
                && let Some(count) = std::str::from_utf8(value)
                    .ok()
                    .and_then(|v| v.parse::<u64>().ok())
            {
                *value = count.saturating_sub(1).to_string().into_bytes();
            }
            Ok(())
        })
    }
}
