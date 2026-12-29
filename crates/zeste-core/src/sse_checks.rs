//! The compile errors of an enum of server-sent events
//! (`#[derive(SseEvents)]`) and of the id a stream resumes from
//! (`LastEventId`), as doctests: a baseline that compiles, then each
//! mistake. Hidden from the documentation; `tests/errors.rs` holds each to
//! its `// error:` comment.
//!
//! An enum of events, answered by an `sse` action:
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer, SseEvents, actions};
//! # use zeste::api::{ApiError, Ctx, LastEventId, Sse};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_spot")]
//! # pub struct Spot { pub id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Spot)]
//! # pub struct SpotOut { pub id: Option<i64> }
//! # #[derive(Resource)]
//! # #[resource(model = Spot, path = "spots", out = SpotOut, actions)]
//! # #[rule(anyone)]
//! # pub struct SpotResource;
//! #[derive(serde::Serialize, zeste::JsonSchema)]
//! pub struct Progress { pub done: u32 }
//! #[derive(SseEvents)]
//! pub enum RunEvent {
//!     Progress(Progress),
//!     Line(String),
//!     #[sse(name = "finished")]
//!     Done,
//! }
//! #[actions]
//! impl SpotResource {
//!     #[action(GET, sse)]
//!     pub async fn run(_ctx: &Ctx, last: LastEventId) -> Result<Sse<RunEvent>, ApiError> {
//!         let _resumed = last.0.is_some();
//!         Ok(Sse::new(futures_util::stream::iter([RunEvent::Done])))
//!     }
//! }
//! ```
//!
//! On a struct:
//!
//! ```compile_fail
//! #[derive(zeste::SseEvents)]
//! pub struct Progress { pub done: u32 }
//! // error: `SseEvents` is derived on an enum, a variant per event
//! ```
//!
//! A variant of two values, or of named fields:
//!
//! ```compile_fail
//! #[derive(zeste::SseEvents)]
//! pub enum RunEvent { Progress(u32, u32) }
//! // error: an event is a variant with one value or none (`Progress(Progress)`, `Done`): put its fields in a struct of their own
//! ```
//!
//! ```compile_fail
//! #[derive(zeste::SseEvents)]
//! pub enum RunEvent { Progress { done: u32 } }
//! // error: an event is a variant with one value or none
//! ```
//!
//! Two events of one name:
//!
//! ```compile_fail
//! #[derive(zeste::SseEvents)]
//! pub enum RunEvent {
//!     Done,
//!     #[sse(name = "done")]
//!     Finished,
//! }
//! // error: two events are named `done`: rename one with `#[sse(name = "…")]`
//! ```
//!
//! A name the protocol cannot carry, and an unknown key:
//!
//! ```compile_fail
//! #[derive(zeste::SseEvents)]
//! pub enum RunEvent {
//!     #[sse(name = "run done")]
//!     Done,
//! }
//! // error: an event's name is one word: not empty, no space nor line break
//! ```
//!
//! ```compile_fail
//! #[derive(zeste::SseEvents)]
//! pub enum RunEvent {
//!     #[sse(rename = "end")]
//!     Done,
//! }
//! // error: expected `name = "…"`, the event's name
//! ```
//!
//! A value without a JSON schema:
//!
//! ```compile_fail
//! #[derive(serde::Serialize)]
//! pub struct Progress { pub done: u32 }
//! #[derive(zeste::SseEvents)]
//! pub enum RunEvent { Progress(Progress) }
//! // error: `Progress` has no JSON schema
//! ```
//!
//! An enum of events answered as JSON, by an action not marked `sse`:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer, SseEvents, actions};
//! # use zeste::api::{ApiError, Ctx};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_spot")]
//! # pub struct Spot { pub id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Spot)]
//! # pub struct SpotOut { pub id: Option<i64> }
//! # #[derive(Resource)]
//! # #[resource(model = Spot, path = "spots", out = SpotOut, actions)]
//! # #[rule(anyone)]
//! # pub struct SpotResource;
//! #[derive(SseEvents)]
//! pub enum RunEvent { Done }
//! #[actions]
//! impl SpotResource {
//!     #[action(GET)]
//!     pub async fn run(_ctx: &Ctx) -> Result<RunEvent, ApiError> {
//!         Ok(RunEvent::Done)
//!     }
//! }
//! // error: the action `run` answers events (`Sse<T>`): mark it `#[action(GET, sse)]`
//! ```
//!
//! `LastEventId` on an action that sends no events:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer, actions};
//! # use zeste::api::{ApiError, Ctx, LastEventId};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_spot")]
//! # pub struct Spot { pub id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Spot)]
//! # pub struct SpotOut { pub id: Option<i64> }
//! # #[derive(Resource)]
//! # #[resource(model = Spot, path = "spots", out = SpotOut, actions)]
//! # #[rule(anyone)]
//! # pub struct SpotResource;
//! #[actions]
//! impl SpotResource {
//!     #[action(GET)]
//!     pub async fn since(_ctx: &Ctx, last: LastEventId) -> Result<Vec<String>, ApiError> {
//!         Ok(last.0.into_iter().collect())
//!     }
//! }
//! // error: `LastEventId` is the id a browser's `EventSource` sends when it connects again to a stream: the action `since` sends none, mark it `#[action(GET, sse)]`
//! ```
