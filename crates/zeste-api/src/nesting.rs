//! Nested routes (drf-nested-routers): a resource served under its
//! parent's objects, `/trains/{train}/wagons`, beside or instead of its
//! own routes (`/wagons`). Zeste's feature `nested-routes`.
//!
//! ```ignore
//! # // from: examples/api/src/trains/wagons.rs#nested
//! #[derive(Resource)]
//! #[resource(model = Wagon, path = "wagons", out = WagonOut, input = WagonIn,
//!            nested(under = TrainResource, by = train_id))]
//! #[rule(staff)]
//! #[rule(authenticated, actions(list, retrieve))]
//! #[ordering(by(id, position), default("position"))]
//! pub struct WagonResource;
//! ```
//!
//! A nested form of a resource (a [`Nesting`]) is served by
//! [`ServeNested`]: every request first reads each parent of its path
//! through the parent resource's rules and mode (one it may not see, or
//! that does not exist, is a 404), then runs the resource's own pipeline
//! with the list and every object filtered by the last parent's key
//! ([`Within`]); a creation and a change take that key from the URL, not
//! from the body.
//!
//! A form may be named (`nested(name = "in_region", ..)`) for another
//! resource to go under it (`nested(under = StationResource::in_region,
//! by = station_id)`): `/regions/{region}/stations/{station}/notes`, each
//! level's parent checked. The derive writes all of it: an application
//! only writes `nested(..)`, and mounts the resource as any other.
//!
//! [`Level`], [`Nesting`] and [`Within`] are here; the rest by concern:
//! `level.rs` (a parent's key, read, filtered on, written; its check),
//! `form.rs` (a nested form and its name), `within.rs` (the parents a
//! request is under), `serve.rs` ([`ServeNested`]).

mod form;
mod level;
mod serve;
mod within;

use std::any::{Any, TypeId};
use std::sync::Arc;

use serde_json::Value;

use crate::auth::{BoxFuture, Ctx};
use crate::error::ApiError;
use crate::resource::Resource;

pub use form::{Append, Form, HasForm};
pub use level::{KeyTo, KeyedBy, Link, Setter, filter, parent_json, root, set};
pub use serve::{Info, ServeNested};
pub use within::switched_off;

/// How a parent of a nested route is read: whether the request may see
/// its object `key`, inside the level above's object (`outer`).
type Check = Arc<
    dyn for<'a> Fn(&'a Ctx, &'a str, Option<&'a str>) -> BoxFuture<'a, Result<(), ApiError>>
        + Send
        + Sync,
>;

/// One parent of a nested route: `/trains/{train}` of
/// `/trains/{train}/wagons`.
#[derive(Clone)]
pub struct Level {
    /// The parent resource's path: `trains`.
    pub path: &'static str,
    /// The name of its segment, from the key of the level below
    /// (`train` for `train_id`): `{train}`.
    pub segment: &'static str,
    /// Its model's table: a write to it may change what is seen below.
    pub table: &'static str,
    /// The parent resource's type: what `check` looks for among the
    /// mounted ones.
    pub resource: TypeId,
    /// Its name, for the messages: `TrainResource`.
    pub name: &'static str,
    /// Whether a rule lets someone retrieve it: without, every route
    /// below it is a 404.
    pub retrievable: bool,
    /// The prefix its keys have in a URL (`st` of `st_3`), when its model
    /// has one.
    pub prefix: Option<&'static str>,
    check: Check,
    schema: fn() -> Value,
}

/// A nested form of the resource `R`: its parents, the column that holds
/// the last one's key, how it is filtered and set. The derive writes one
/// per `nested(..)`.
pub struct Nesting<R: Resource> {
    /// Its name: `nested(name = "…")`, or its segments joined (`train`,
    /// `in_region_station`). Its operations' ids carry it.
    pub name: &'static str,
    /// Whether the resource keeps its own routes beside it.
    pub flat: bool,
    /// Its parents, the outermost first.
    pub parents: Vec<Level>,
    /// The child's column that holds the last parent's key (`train_id`).
    pub column: &'static str,
    filter: Link<R::Model>,
    set: Setter<R::Model>,
    json: fn(&str) -> Option<Value>,
}

/// The parents a request of a nested route was given, once each was seen:
/// what [`Ctx::parents`] tells, and what restricts the resource's query.
pub struct Within {
    /// The form's name.
    pub form: &'static str,
    /// Each parent's segment and its key as the URL has it, the outermost
    /// first.
    pub parents: Vec<(&'static str, String)>,
    applied: Box<dyn Any + Send + Sync>,
}

/// What restricts a model's queries and sets its inserts.
struct Applied<M: 'static> {
    filter: Link<M>,
    set: Setter<M>,
    key: String,
}
