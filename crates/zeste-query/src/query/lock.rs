//! A read that locks its rows (`FOR UPDATE`, `FOR SHARE`) and what it does
//! with a row another transaction holds (`SKIP LOCKED`, `NOWAIT`): Django's
//! `select_for_update(skip_locked=True, nowait=True)`. And `DISTINCT ON`:
//! Django's `.distinct("field")`.

use crate::expr::Expr;

use super::Query;
use crate::path::SelectList;

/// How a read locks its rows (only the base table's: an outer-joined row
/// cannot be locked).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Lock {
    /// `FOR UPDATE` (`true`) or `FOR SHARE`.
    pub(crate) update: bool,
    /// What a row another transaction holds does to the read.
    pub(crate) wait: Wait,
}

/// A row locked by another transaction: waited for, skipped, or an error
/// at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wait {
    Block,
    Skip,
    Fail,
}

impl Lock {
    /// What follows the query, its table quoted: `FOR UPDATE OF "t" SKIP
    /// LOCKED`.
    pub(crate) fn sql(&self, table: &str) -> String {
        let strength = if self.update { "UPDATE" } else { "SHARE" };
        let wait = match self.wait {
            Wait::Block => "",
            Wait::Skip => " SKIP LOCKED",
            Wait::Fail => " NOWAIT",
        };
        format!("FOR {strength} OF {table}{wait}")
    }
}

impl<M> Query<M> {
    fn locked(mut self, change: impl FnOnce(&mut Lock)) -> Self {
        let mut lock = self.select.lock.unwrap_or(Lock {
            update: true,
            wait: Wait::Block,
        });
        change(&mut lock);
        self.select.lock = Some(lock);
        self
    }

    /// Locks the selected rows until the end of the transaction
    /// (`SELECT … FOR UPDATE`): another transaction that would change or
    /// lock them waits.
    pub fn for_update(self) -> Self {
        self.locked(|lock| lock.update = true)
    }

    /// Locks the selected rows against changes, not against other
    /// readers that lock them so (`FOR SHARE`).
    pub fn for_share(self) -> Self {
        self.locked(|lock| lock.update = false)
    }

    /// Leaves out the rows another transaction has locked, rather than
    /// waiting for them (`SKIP LOCKED`): a queue's workers each take
    /// their own. Locks `FOR UPDATE` unless [`for_share`](Query::for_share)
    /// says otherwise.
    pub fn skip_locked(self) -> Self {
        self.locked(|lock| lock.wait = Wait::Skip)
    }

    /// Fails at once on a row another transaction has locked, rather than
    /// waiting (`NOWAIT`: PostgreSQL's error `55P03`, `lock_not_available`).
    /// Locks `FOR UPDATE` unless [`for_share`](Query::for_share) says
    /// otherwise.
    pub fn nowait(self) -> Self {
        self.locked(|lock| lock.wait = Wait::Fail)
    }

    /// One row per value of `keys` (`SELECT DISTINCT ON (keys)`): the first
    /// in the query's order. The order starts with the same keys, in any
    /// order and direction (PostgreSQL's rule); a query without an order
    /// is ordered by them. `.distinct_on(Station::region_id())`,
    /// `.distinct_on((a, b))`.
    pub fn distinct_on(mut self, keys: impl SelectList) -> Self {
        let keys = keys.into_items().into_iter().map(|item| item.expr);
        self.select.distinct_on.extend(keys);
        self
    }
}

/// The keys of a `DISTINCT ON`, as given.
pub(crate) type DistinctOn = Vec<Expr>;
