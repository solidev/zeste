//! What an application says of the identities kept: the builder methods
//! of [`Auth`](crate::Auth) that set `Config.identity_cache`.

use std::time::Duration;

use crate::{Auth, AuthUser};

impl<U: AuthUser> Auth<U> {
    /// Keeps each user's identity (their row, groups, and what the
    /// `identity` hook adds) for `ttl` at most, in the process's memory: a
    /// request of a user whose identity is kept reads no table to know who
    /// they are. A write zeste commits to a table the identity was built
    /// from makes it stale at once (in every process, with the cache
    /// plugin); a write by another program, within `ttl`. Off by default;
    /// `ZESTE_AUTH_IDENTITY_TTL` (seconds) sets it from the environment.
    pub fn cache_identity(mut self, ttl: Duration) -> Auth<U> {
        self.config.identity_cache.ttl = (!ttl.is_zero()).then_some(ttl);
        self
    }

    /// The most identities kept (10,000 by default): beyond, the oldest go.
    pub fn identity_capacity(mut self, capacity: usize) -> Auth<U> {
        self.config.identity_cache.capacity = capacity.max(1);
        self
    }

    /// Tables the `identity` hook reads by hand-written SQL whose tables
    /// zeste cannot tell: a write to them makes the identities stale too.
    pub fn identity_reads(mut self, tables: &[&str]) -> Auth<U> {
        let reads = &mut self.config.identity_cache.reads;
        reads.extend(tables.iter().map(|t| (*t).to_owned()));
        self
    }

    /// Keeps the identities in a test's pinned transaction too: for a
    /// test of the keeping itself. Off otherwise in tests, which read what
    /// they wrote.
    pub fn cache_identity_in_tests(mut self) -> Auth<U> {
        self.config.identity_cache.in_tests = true;
        self
    }

    /// `ZESTE_AUTH_IDENTITY_TTL`, seconds (`0`: off); a value that is no
    /// number is an error when the application starts.
    pub(crate) fn identity_ttl_from_env(self) -> Result<Auth<U>, String> {
        match zeste::db::settings::text("ZESTE_AUTH_IDENTITY_TTL") {
            None => Ok(self),
            Some(text) => {
                let seconds: u64 = text.trim().parse().map_err(|_| {
                    format!("ZESTE_AUTH_IDENTITY_TTL={text}: a number of seconds (0: off)")
                })?;
                Ok(self.cache_identity(Duration::from_secs(seconds)))
            }
        }
    }
}
