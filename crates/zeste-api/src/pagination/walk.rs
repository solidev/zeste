//! A page looked for along the index of its order, for a while
//! (`#[resource(walk = "300ms")]`).
//!
//! For `WHERE … ORDER BY id LIMIT 20`, PostgreSQL may walk the index of
//! `id` until twenty rows match. It is the quickest way when they are many
//! and spread, and reads the whole table when they are few or all at its
//! end, which its statistics do not tell. So the page is read under a limit
//! of time, and past it read again, its rows found first
//! ([`Query::found_first`]).

use std::time::Duration;

use zeste_db::Db;
use zeste_query::Query;

/// How long a page may be looked for, when its list says so and has
/// filters: without any, the first rows of the index are the page.
#[derive(Debug, Clone, Copy)]
pub(super) struct Walk(Option<Duration>);

impl Walk {
    /// `rows`: the list's, before a cursor's position, which starts the
    /// walk at its place and is not a filter to look for.
    pub(super) fn of<M: zeste_query::Model>(limit: Option<Duration>, rows: &Query<M>) -> Walk {
        Walk(limit.filter(|_| rows.as_select().is_filtered()))
    }

    /// What reads the page first: `db` under the limit, or `db`.
    pub(super) fn first(self, db: &Db) -> Db {
        match self.0 {
            Some(limit) => db.within(limit),
            None => db.clone(),
        }
    }

    /// What reads it again, after a first reading that failed so: the
    /// query that finds its rows first. `None`: the failure is the answer.
    pub(super) fn again<M: zeste_query::Model>(
        self,
        failed: &zeste_db::Error,
        page: Query<M>,
    ) -> Option<Query<M>> {
        let limit = self.0.filter(|_| failed.is_timeout())?;
        tracing::debug!(
            target: "zeste::pagination",
            "{}: a page not found in {limit:?} along the index of its order: its rows are found \
             first, then sorted",
            M::TABLE
        );
        Some(page.found_first())
    }
}
