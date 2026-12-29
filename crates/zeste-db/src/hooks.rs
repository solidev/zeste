//! What a model's writes do beyond its own row: Django's signals, for the
//! writes zeste makes of an object.
//!
//! A [`ModelHook`] runs **after** an insert or an update, and **before** a
//! deletion, with the [`Db`] of the write: it may read and write other
//! tables, and what it does is kept or dropped with the write, in the same
//! transaction. A model lists its hooks with `#[model(hooks(…))]`; the
//! `Model` derive implements [`ModelHooks`] by running them in that order.
//!
//! ```ignore
//! # // from: examples/queries/src/models/journey.rs#hook
//! /// When a journey changes trains, the seats booked on it are given again.
//! pub struct ReseatPassengers;
//!
//! impl ModelHook<Journey> for ReseatPassengers {
//!     const OLD: bool = true; // `updated` gets the row as it was
//!
//!     async fn updated(db: &Db, old: Option<&Journey>, new: &Journey) -> Result<(), Error> {
//!         if old.is_some_and(|old| old.train_id != new.train_id) {
//!             let update = Update::<Reservation>::new()
//!                 .set(Reservation::to_reseat(), true)
//!                 .filter(Reservation::journey_id().eq(new.id));
//!             db.execute(&update).await?;
//!         }
//!         Ok(())
//!     }
//! }
//!
//! /// A train that goes from a station to another.
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "railway_journey", hooks(ReseatPassengers))]
//! pub struct Journey {
//!     pub id: JourneyId,
//!     #[column(max_length = 20, unique)]
//!     pub code: String,
//!     #[fk(Train)]
//!     pub train_id: TrainId,
//!     #[fk(Station)]
//!     pub origin_id: StationId,
//!     pub departs_at: Timestamp,
//! }
//! ```
//!
//! **What runs them**: a model's own writes (`insert`, `save`, `update`,
//! `delete`, `delete_cascade` for the deleted object itself) and every
//! write of a resource of the model (create, update, delete).
//!
//! **What does not**: the `_raw` variants, and a query run by the `Db`
//! (`db.execute(&Update…)`). Django's `QuerySet.update()` sends no signal
//! either: a hook is about an object, a query about rows.
//!
//! Unlike a `ModelBehaviour` (in zeste-query), which rewrites the statement
//! itself (`Tracking` adds `updated`), a hook runs statements of its own:
//! it needs a `Db`, which is why it lives here.

use std::future::Future;

use zeste_query::Model;

use crate::{Db, Error};

/// One hook of the model `M`'s writes. Every function does nothing by
/// default: a hook writes those it needs.
pub trait ModelHook<M: Model + Sync>: 'static {
    /// Whether [`ModelHook::updated`] needs the row as it was before the
    /// update. A model's `save` then reads it first (`FOR UPDATE`, in the
    /// write's transaction); a resource has it already.
    const OLD: bool = false;

    /// After an insert: `new` is the row as the database has it, its key
    /// and defaults included.
    fn inserted(db: &Db, new: &M) -> impl Future<Output = Result<(), Error>> + Send {
        let _ = (db, new);
        async { Ok(()) }
    }

    /// After an update: `new` is the row as written; `old` the row before,
    /// when [`ModelHook::OLD`] asked for it (a resource always gives it).
    fn updated(
        db: &Db,
        old: Option<&M>,
        new: &M,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        let _ = (db, old, new);
        async { Ok(()) }
    }

    /// Before a deletion: the row is still there.
    fn deleting(db: &Db, row: &M) -> impl Future<Output = Result<(), Error>> + Send {
        let _ = (db, row);
        async { Ok(()) }
    }
}

/// Every hook of a model, run in the order `#[model(hooks(…))]` lists them.
/// The `Model` derive implements it for every model; with no hooks, it
/// does nothing and costs nothing ([`ModelHooks::ANY`] is false, so no row
/// is read and no transaction opened).
pub trait ModelHooks: Model + Sync + Sized {
    /// The model has hooks.
    const ANY: bool = false;
    /// One of them needs the row before an update.
    const OLD: bool = false;

    /// Runs each hook's [`ModelHook::inserted`], in order, after an insert.
    fn inserted(db: &Db, new: &Self) -> impl Future<Output = Result<(), Error>> + Send {
        let _ = (db, new);
        async { Ok(()) }
    }

    /// Runs each hook's [`ModelHook::updated`], in order, after an update.
    fn updated(
        db: &Db,
        old: Option<&Self>,
        new: &Self,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        let _ = (db, old, new);
        async { Ok(()) }
    }

    /// Runs each hook's [`ModelHook::deleting`], in order, before a deletion.
    fn deleting(db: &Db, row: &Self) -> impl Future<Output = Result<(), Error>> + Send {
        let _ = (db, row);
        async { Ok(()) }
    }
}

/// Runs `body` so that a write and its hooks are kept or dropped together:
/// in a transaction of its own when `hooked` and `db` is a pool's, as it is
/// otherwise (`db` already a transaction's, or nothing to run after the
/// write).
pub async fn atomic<T>(
    db: &Db,
    hooked: bool,
    body: impl AsyncFnOnce(&Db) -> Result<T, Error>,
) -> Result<T, Error> {
    if !hooked || db.in_transaction() {
        return body(db).await;
    }
    let tx = db.begin().await?;
    match body(tx.db()).await {
        Ok(value) => {
            tx.commit().await?;
            Ok(value)
        }
        Err(error) => {
            // The rollback's own failure would hide the reason: the
            // transaction is dropped either way, and a dropped one is rolled
            // back by the server.
            let _ = tx.rollback().await;
            Err(error)
        }
    }
}
