//! Locks that do not stay poisoned.
//!
//! The standard library poisons a lock when a thread panics while holding
//! it, and every later `lock()` then fails: one panic becomes a panic, or
//! a refusal, on every request after it. What zeste keeps behind its locks
//! (a cache's values, a registry, a list of observers) is still usable
//! after a panic: a collection's own operations leave it valid. So these
//! take the value back from a poisoned lock.

use std::sync::{Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

/// A mutex taken whatever happened to its last holder.
pub trait Held<T> {
    /// The guard, even when a holder panicked: what it protects is a cache or
    /// a list, never left half-written.
    fn held(&self) -> MutexGuard<'_, T>;
}

impl<T> Held<T> for Mutex<T> {
    fn held(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A read-write lock taken whatever happened to its last holder.
pub trait Shared<T> {
    /// The lock for reading, even when a holder panicked.
    fn reading(&self) -> RwLockReadGuard<'_, T>;
    /// The lock for writing, even when a holder panicked.
    fn writing(&self) -> RwLockWriteGuard<'_, T>;
}

impl<T> Shared<T> for RwLock<T> {
    fn reading(&self) -> RwLockReadGuard<'_, T> {
        self.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn writing(&self) -> RwLockWriteGuard<'_, T> {
        self.write().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// A panic while the lock is held does not take the value away.
    #[test]
    fn a_panic_does_not_keep_the_lock() {
        let mutex = Arc::new(Mutex::new(vec![1]));
        let shared = Arc::new(RwLock::new(1));
        let (m, s) = (mutex.clone(), shared.clone());
        let panicked = std::thread::spawn(move || {
            let _held = m.held();
            let _writing = s.writing();
            panic!("while holding both");
        })
        .join();
        assert!(panicked.is_err());
        assert!(mutex.is_poisoned() && shared.is_poisoned());

        mutex.held().push(2);
        assert_eq!(*mutex.held(), [1, 2]);
        *shared.writing() += 1;
        assert_eq!(*shared.reading(), 2);
    }
}
