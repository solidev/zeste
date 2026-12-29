//! Transactions: [`Db::begin`] and the [`Tx`] it opens.
//!
//! A transaction holds one connection of the pool (`TxConn`, in
//! `postgres.rs`) until it is committed, rolled back or dropped; on a test's
//! pinned connection it is a savepoint instead (`pinned.rs`). The tables it
//! wrote are told to the observers on commit only.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use super::{Conn, Db, Handle, TxConn, pinned};
use crate::Error;
use crate::locks::Held as _;

/// An open transaction. Dropped without [`Tx::commit`], it is rolled back.
///
/// On a pinned `Db` ([`Db::pinned`]), a savepoint.
pub struct Tx {
    db: Db,
    conn: TxOf,
}

enum TxOf {
    Conn(Arc<TxConn>),
    /// A savepoint of a pool's transaction (a `begin` inside it).
    Nested(super::savepoint::Nested),
    /// A savepoint of a test's pinned connection; inside another, that
    /// one (what it wrote goes there on commit).
    Savepoint(Arc<pinned::Savepoint>, Option<Arc<pinned::Savepoint>>),
}

impl Tx {
    /// A `Db` whose every statement runs in this transaction. Do not keep it
    /// past the commit or rollback.
    pub fn db(&self) -> &Db {
        &self.db
    }

    /// Commits: what the transaction wrote is kept, and told to the
    /// observers ([`Db::observe`]).
    pub async fn commit(self) -> Result<(), Error> {
        self.finish("COMMIT").await
    }

    /// Rolls back: nothing it wrote is kept, nor told.
    pub async fn rollback(self) -> Result<(), Error> {
        self.finish("ROLLBACK").await
    }

    async fn finish(self, statement: &str) -> Result<(), Error> {
        let commit = statement == "COMMIT";
        let wrote = match &self.conn {
            TxOf::Conn(conn) => {
                self.db.batch_execute(statement).await?;
                conn.finished.store(true, Ordering::SeqCst);
                std::mem::take(&mut *conn.wrote.held())
            }
            // Told with the outer transaction's commit, which holds them
            // (the same connection).
            TxOf::Nested(nested) => {
                nested.finish(commit).await?;
                Vec::new()
            }
            TxOf::Savepoint(savepoint, outer) => {
                savepoint.finish(commit).await?;
                let wrote = std::mem::take(&mut *savepoint.wrote.held());
                if let (true, Some(outer)) = (commit, outer) {
                    let mut held = outer.wrote.held();
                    for table in wrote {
                        if !held.contains(&table) {
                            held.push(table);
                        }
                    }
                    return Ok(());
                }
                wrote
            }
        };
        if commit {
            self.db.observers.committed(&self.db.role.database, &wrote);
        }
        Ok(())
    }
}

impl Db {
    /// Whether this `Db` is a transaction's ([`Tx::db`]): its statements
    /// run in it, and [`Db::begin`] opens a savepoint in it.
    pub fn in_transaction(&self) -> bool {
        matches!(self.conn, Conn::Tx(_) | Conn::PinnedTx(_))
    }

    /// Opens a transaction on a connection of its own (on a pinned `Db`,
    /// a savepoint: [`Db::pinned`]). On a transaction's `Db`, a savepoint
    /// in it, which the `Tx` releases or rolls back to (Django's nested
    /// `atomic()`): a function that begins its own transaction can be
    /// called inside another's.
    pub async fn begin(&self) -> Result<Tx, Error> {
        let set = self.locals.as_ref().map(|l| l.statement());
        let (conn, tx) = match &self.conn {
            Conn::Tx(conn) => {
                let nested = conn.savepoint(set.as_deref()).await?;
                (Conn::Tx(conn.clone()), TxOf::Nested(nested))
            }
            Conn::PinnedTx(outer) => {
                let savepoint = Arc::new(outer.pin.savepoint(set.as_deref()).await?);
                (
                    Conn::PinnedTx(savepoint.clone()),
                    TxOf::Savepoint(savepoint, Some(outer.clone())),
                )
            }
            Conn::Pinned(pin) => {
                let savepoint = Arc::new(pin.savepoint(set.as_deref()).await?);
                (
                    Conn::PinnedTx(savepoint.clone()),
                    TxOf::Savepoint(savepoint, None),
                )
            }
            Conn::Pool(_) => {
                let Handle::Pooled(client) = self.client().await? else {
                    return Err(Error::Config("a pool gave no connection".to_owned()));
                };
                // The locals with the `BEGIN`: one round trip.
                match &self.locals {
                    Some(locals) => {
                        client
                            .batch_execute(&format!("BEGIN; {};", locals.statement()))
                            .await?
                    }
                    None => client.batch_execute("BEGIN").await?,
                }
                let conn = Arc::new(TxConn {
                    client: Some(*client),
                    finished: AtomicBool::new(false),
                    wrote: Mutex::default(),
                    next: std::sync::atomic::AtomicU64::new(1),
                    pending: Mutex::default(),
                });
                (Conn::Tx(conn.clone()), TxOf::Conn(conn))
            }
        };
        Ok(Tx {
            db: Db {
                conn,
                role: self.role.clone(),
                observers: self.observers.clone(),
                recording: self.recording.clone(),
                locals: self.locals.clone(),
            },
            conn: tx,
        })
    }
}
