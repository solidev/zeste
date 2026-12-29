//! One connection in a transaction that is never committed: what a test
//! runs in (Django's `TestCase`), rolled back when the test ends.
//!
//! [`Db::pinned`](super::Db::pinned) opens it. Every statement of every
//! `Db` made from it runs on that connection, one at a time. Inside it:
//!
//! - [`Db::begin`](super::Db::begin) opens a savepoint, which its `Tx`
//!   releases (commit) or rolls back to, as a transaction would be; a
//!   `Tx` dropped without either is rolled back to before the next
//!   statement. A `begin` inside it opens another savepoint, as on a pool.
//! - A statement outside any `Tx` runs in a savepoint of its own: one that
//!   fails (a refused write, a unique index) is rolled back alone, and
//!   the test goes on, as it would with autocommit. (Django's `TestCase`
//!   aborts the whole transaction there.)
//! - Savepoints are a stack, and the tasks that open them are not: a
//!   savepoint finished while one opened after it is still open waits for
//!   it, and is released (or rolled back to) when the inner one is done.
//!
//! What a single connection cannot give: real concurrency (two
//! transactions racing), a second connection seeing the rows (a replica,
//! another process, `LISTEN`), a pool (`pool_status` is `None`), a clock
//! that moves inside the transaction (`now()` is its start:
//! `statement_timestamp()` moves). Those tests use a schema of their own.

use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

use crate::Error;
use crate::locks::Held as _;

/// The pinned connection, shared by every `Db` made from it.
pub(super) struct PinConn {
    pub(super) client: tokio_postgres::Client,
    /// One statement at a time (with its savepoints).
    serial: Arc<AsyncMutex<()>>,
    /// The savepoints open, innermost last.
    stack: Mutex<Vec<Arc<Flag>>>,
    next: AtomicU64,
}

/// Where a savepoint is: open, or finished and waiting to be sent.
pub(super) struct Flag {
    id: u64,
    state: AtomicU8,
}

const OPEN: u8 = 0;
const RELEASE: u8 = 1;
const ROLLBACK: u8 = 2;

impl Flag {
    fn name(&self) -> String {
        format!("zeste_sp_{}", self.id)
    }
}

/// A savepoint opened by `begin`: the `Tx`'s, and its `Db`'s.
pub(super) struct Savepoint {
    pub(super) pin: Arc<PinConn>,
    flag: Arc<Flag>,
    /// The tables its statements changed, told to the observers on commit.
    pub(super) wrote: Mutex<Vec<&'static str>>,
}

impl Drop for Savepoint {
    fn drop(&mut self) {
        // Neither committed nor rolled back: rolled back to, before the
        // connection's next statement.
        let _ =
            self.flag
                .state
                .compare_exchange(OPEN, ROLLBACK, Ordering::SeqCst, Ordering::SeqCst);
    }
}

/// The connection, held for one statement.
pub(super) struct Held {
    pub(super) pin: Arc<PinConn>,
    _turn: OwnedMutexGuard<()>,
    /// Outside any `Tx`: the statement has its own savepoint.
    own_savepoint: bool,
}

impl PinConn {
    /// Opens the connection and its transaction.
    pub(super) async fn open(config: &tokio_postgres::Config) -> Result<Arc<PinConn>, Error> {
        let (client, connection) = config.connect(tokio_postgres::NoTls).await?;
        // Ends when the client is dropped: the server then rolls back.
        tokio::spawn(async move {
            let _ = connection.await;
        });
        client.batch_execute("BEGIN").await?;
        Ok(Arc::new(PinConn {
            client,
            serial: Arc::new(AsyncMutex::new(())),
            stack: Mutex::default(),
            next: AtomicU64::new(1),
        }))
    }

    /// The connection for one statement: its turn taken, the savepoints
    /// finished on top of the stack sent, and the statement's own
    /// savepoint opened at the root.
    pub(super) async fn hold(self: &Arc<Self>, root: bool) -> Result<Held, Error> {
        let turn = self.serial.clone().lock_owned().await;
        self.flush().await?;
        if root {
            self.client
                .batch_execute("SAVEPOINT zeste_statement")
                .await?;
        }
        Ok(Held {
            pin: self.clone(),
            _turn: turn,
            own_savepoint: root,
        })
    }

    /// Sends what the savepoints finished on top of the stack wait for.
    async fn flush(&self) -> Result<(), Error> {
        loop {
            let top = {
                let mut stack = self.stack.held();
                match stack.last() {
                    Some(flag) if flag.state.load(Ordering::SeqCst) != OPEN => stack.pop(),
                    _ => None,
                }
            };
            let Some(flag) = top else { return Ok(()) };
            let name = flag.name();
            let released = match flag.state.load(Ordering::SeqCst) {
                RELEASE => self
                    .client
                    .batch_execute(&format!("RELEASE SAVEPOINT {name}"))
                    .await
                    .is_ok(),
                _ => false,
            };
            // Rolled back, or a release refused (a statement inside it
            // failed: a COMMIT is then a ROLLBACK, as PostgreSQL does).
            if !released {
                self.client
                    .batch_execute(&format!(
                        "ROLLBACK TO SAVEPOINT {name}; RELEASE SAVEPOINT {name}"
                    ))
                    .await?;
            }
        }
    }

    /// Opens a savepoint: a `Tx` inside the pinned transaction.
    /// `then`: a statement sent with the `SAVEPOINT` (a transaction's
    /// locals).
    pub(super) async fn savepoint(
        self: &Arc<Self>,
        then: Option<&str>,
    ) -> Result<Savepoint, Error> {
        let _turn = self.serial.clone().lock_owned().await;
        self.flush().await?;
        let flag = Arc::new(Flag {
            id: self.next.fetch_add(1, Ordering::SeqCst),
            state: AtomicU8::new(OPEN),
        });
        let statement = match then {
            Some(then) => format!("SAVEPOINT {}; {then};", flag.name()),
            None => format!("SAVEPOINT {}", flag.name()),
        };
        self.client.batch_execute(&statement).await?;
        self.stack.held().push(flag.clone());
        Ok(Savepoint {
            pin: self.clone(),
            flag,
            wrote: Mutex::default(),
        })
    }
}

impl Savepoint {
    /// Commit (released) or rollback: sent now if it is the innermost
    /// savepoint open, else when those opened after it are done.
    pub(super) async fn finish(&self, commit: bool) -> Result<(), Error> {
        let state = if commit { RELEASE } else { ROLLBACK };
        self.flag.state.store(state, Ordering::SeqCst);
        let _turn = self.pin.serial.clone().lock_owned().await;
        self.pin.flush().await
    }
}

impl Held {
    /// After the statement: its own savepoint released, or rolled back to
    /// when it failed.
    pub(super) async fn done(&self, ok: bool) -> Result<(), Error> {
        if !self.own_savepoint {
            return Ok(());
        }
        let sql = match ok {
            true => "RELEASE SAVEPOINT zeste_statement",
            false => "ROLLBACK TO SAVEPOINT zeste_statement; RELEASE SAVEPOINT zeste_statement",
        };
        Ok(self.pin.client.batch_execute(sql).await?)
    }
}
