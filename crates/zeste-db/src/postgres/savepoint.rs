//! A transaction inside a transaction: [`Db::begin`](super::Db::begin) on
//! a transaction's `Db` opens a savepoint (Django's nested `atomic()`).
//! Its `Tx` releases it (commit) or rolls back to it; dropped without
//! either, it is rolled back to before the connection's next statement.
//! What it wrote is told to the observers when the outer transaction
//! commits, not before.
//!
//! On a test's pinned connection a transaction is already a savepoint
//! (`pinned.rs`): one inside it is another, on the same stack.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::TxConn;
use crate::Error;
use crate::locks::Held as _;

/// A savepoint in a pool's transaction.
pub(super) struct Nested {
    conn: Arc<TxConn>,
    name: String,
    finished: AtomicBool,
}

impl TxConn {
    /// Sends what dropped savepoints wait for (their rollback), before
    /// the connection's next statement.
    pub(super) async fn flush(&self) -> Result<(), Error> {
        let pending: Vec<String> = std::mem::take(&mut *self.pending.held());
        if let (false, Some(client)) = (pending.is_empty(), &self.client) {
            client.batch_execute(&pending.join("; ")).await?;
        }
        Ok(())
    }

    /// Opens a savepoint in the transaction; `then`: a statement sent
    /// with it (the transaction's locals).
    pub(super) async fn savepoint(self: &Arc<Self>, then: Option<&str>) -> Result<Nested, Error> {
        self.flush().await?;
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let name = format!("zeste_nested_{id}");
        let client = self.client.as_ref().ok_or_else(closed)?;
        let sql = match then {
            Some(then) => format!("SAVEPOINT {name}; {then};"),
            None => format!("SAVEPOINT {name}"),
        };
        client.batch_execute(&sql).await?;
        Ok(Nested {
            conn: self.clone(),
            name,
            finished: AtomicBool::new(false),
        })
    }
}

fn closed() -> Error {
    Error::Config("the transaction is over: its connection is closed".to_owned())
}

impl Nested {
    /// Released (`commit`) or rolled back to. A release refused (a
    /// statement inside it failed) rolls back to it, and says why: the
    /// outer transaction goes on.
    pub(super) async fn finish(&self, commit: bool) -> Result<(), Error> {
        self.finished.store(true, Ordering::SeqCst);
        self.conn.flush().await?;
        let client = self.conn.client.as_ref().ok_or_else(closed)?;
        let name = &self.name;
        let back = format!("ROLLBACK TO SAVEPOINT {name}; RELEASE SAVEPOINT {name}");
        if !commit {
            return Ok(client.batch_execute(&back).await?);
        }
        match client
            .batch_execute(&format!("RELEASE SAVEPOINT {name}"))
            .await
        {
            Ok(()) => Ok(()),
            Err(refused) => {
                client.batch_execute(&back).await?;
                Err(refused.into())
            }
        }
    }
}

impl Drop for Nested {
    fn drop(&mut self) {
        if !self.finished.load(Ordering::SeqCst) {
            let name = &self.name;
            self.conn.pending.held().push(format!(
                "ROLLBACK TO SAVEPOINT {name}; RELEASE SAVEPOINT {name}"
            ));
        }
    }
}
