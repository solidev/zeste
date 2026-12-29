//! What a model's writes run, wherever they come from: the model's own
//! (`station.save(&db)`) and a resource's.
//!
//! A [`ModelBehaviour`] is about the data (when a row was changed, a
//! column computed from another), so it needs no request: the `Model`
//! derive's `#[model(behaviours(Tracking, Content))]` lists them, and
//! implements [`ModelWrites`] by running them in that order.

use crate::meta::Model;
use crate::query::{Insert, Update};

/// A behaviour of the model `M`'s writes.
pub trait ModelBehaviour<M: Model>: 'static {
    /// The columns the model must have.
    const COLUMNS: &'static [&'static str] = &[];

    /// The columns every insert sets, whatever the object held: an input
    /// generated from the model leaves them out, and they count as
    /// written for the required columns of a resource's creation. Empty
    /// by default: a behaviour that says nothing writes nothing. A column
    /// written only when another one is (a compiled target) is listed too.
    const WRITES: &'static [&'static str] = &[];

    /// Before an insert.
    fn inserting(insert: Insert<M>) -> Insert<M> {
        insert
    }

    /// Before an update (it may add columns: `updated`).
    fn updating(update: Update<M>) -> Update<M> {
        update
    }
}

/// What every write of a model runs: its behaviours. The `Model` derive
/// implements it.
pub trait ModelWrites: Model + Sized {
    /// Runs each behaviour's [`ModelBehaviour::inserting`], in order.
    fn inserting(insert: Insert<Self>) -> Insert<Self> {
        insert
    }

    /// Runs each behaviour's [`ModelBehaviour::updating`], in order.
    fn updating(update: Update<Self>) -> Update<Self> {
        update
    }
}
