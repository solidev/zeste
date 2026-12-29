//! One making at once per key, in a process: the requests that miss the
//! same piece together wait for the first one's, then read what it kept
//! (`Cache::one_at_once`). Across processes sharing a Redis, each process
//! makes it once.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::sync::OwnedMutexGuard;

use super::Cache;
use zeste::db::locks::Held as _;

/// The keys being made, each with its lock.
#[derive(Default)]
pub(super) struct Flights(Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>);

/// The right to make `key`; the others wait for it to be dropped.
pub struct Flight {
    _guard: OwnedMutexGuard<()>,
    flights: Arc<super::Inner>,
    key: String,
}

impl Drop for Flight {
    fn drop(&mut self) {
        let mut map = self.flights.flights.0.held();
        // The last one out takes the lock away: the map holds the keys
        // being made only.
        if map
            .get(&self.key)
            .is_some_and(|lock| Arc::strong_count(lock) <= 2)
        {
            map.remove(&self.key);
        }
    }
}

impl Cache {
    /// Waits until no other request of this process makes `key`, and
    /// takes the right to: read the store again after it (another may
    /// have kept it meanwhile), then make and keep it.
    pub async fn one_at_once(&self, key: &str) -> Flight {
        let lock = self
            .inner
            .flights
            .0
            .held()
            .entry(key.to_owned())
            .or_default()
            .clone();
        Flight {
            _guard: lock.lock_owned().await,
            flights: self.inner.clone(),
            key: key.to_owned(),
        }
    }
}
