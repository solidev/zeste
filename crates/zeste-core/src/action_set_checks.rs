//! The compile errors of action sets (`#[actions(set = Name)]`, a
//! resource's `actions(..)`, a view's), as doctests: a baseline that
//! compiles, then each mistake. Hidden from the documentation;
//! `tests/errors.rs` holds each to its `// error:` comment.
//!
//! The baseline: a resource whose actions are in two sets, in two
//! modules, and a view of two sets.
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer, View, actions};
//! # use zeste::api::{ApiError, Ctx};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_spot")]
//! # pub struct Spot { pub id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Spot)]
//! # pub struct SpotOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = Spot, path = "spots", out = SpotOut, actions(scans::Scans, print::Print))]
//! #[rule(anyone, actions(list, upload, send))]
//! pub struct SpotResource;
//!
//! mod scans {
//!     use super::*;
//!     #[actions(set = Scans)]
//!     impl SpotResource {
//!         #[action(POST, path = "scans")]
//!         pub async fn upload(_ctx: &Ctx, spot: Spot) -> Result<i64, ApiError> {
//!             Ok(spot.id)
//!         }
//!     }
//! }
//!
//! mod print {
//!     use super::*;
//!     #[actions(set = Print)]
//!     impl SpotResource {
//!         #[action(POST, path = "print")]
//!         pub async fn send(_ctx: &Ctx, spot: Spot) -> Result<i64, ApiError> {
//!             Ok(spot.id)
//!         }
//!
//!         /// One name on the list and on an object is two actions.
//!         #[action(GET, name = "send", path = "sent")]
//!         pub async fn sent(_ctx: &Ctx) -> Result<i64, ApiError> {
//!             Ok(0)
//!         }
//!     }
//! }
//!
//! #[derive(View)]
//! #[view(path = "board", actions(Live, Totals))]
//! #[rule(anyone, actions(live))]
//! pub struct Board;
//!
//! #[actions(set = Live)]
//! impl Board {
//!     #[action(GET)]
//!     pub async fn live(_ctx: &Ctx) -> Result<i64, ApiError> {
//!         Ok(1)
//!     }
//! }
//!
//! #[actions(set = Totals)]
//! impl Board {
//!     #[action(GET)]
//!     pub async fn totals(_ctx: &Ctx) -> Result<i64, ApiError> {
//!         Ok(2)
//!     }
//! }
//! # fn main() {}
//! ```
//!
//! Two sets that name one action (of one kind: both on an object):
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer, actions};
//! # use zeste::api::{ApiError, Ctx};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_spot")]
//! # pub struct Spot { pub id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Spot)]
//! # pub struct SpotOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = Spot, path = "spots", out = SpotOut, actions(Scans, Print))]
//! #[rule(anyone)]
//! pub struct SpotResource;
//!
//! #[actions(set = Scans)]
//! impl SpotResource {
//!     #[action(POST, path = "scans")]
//!     pub async fn upload(_ctx: &Ctx, spot: Spot) -> Result<i64, ApiError> { Ok(spot.id) }
//! }
//!
//! #[actions(set = Print)]
//! impl SpotResource {
//!     #[action(POST, name = "upload", path = "print")]
//!     pub async fn print(_ctx: &Ctx, spot: Spot) -> Result<i64, ApiError> { Ok(spot.id) }
//! }
//! // error: the action sets `Scans` and `Print` of `SpotResource` both have an action named `upload` (on an object): a request finds its action by name, and the name is its rules' and its operationId's. Rename one (`#[action(.., name = "…")]`)
//! ```
//!
//! Two sets on one route (a segment's name aside):
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions};
//! # use zeste::api::{ApiError, Ctx};
//! #[derive(View)]
//! #[view(path = "board", actions(Live, Totals))]
//! #[rule(anyone)]
//! pub struct Board;
//!
//! #[actions(set = Live)]
//! impl Board {
//!     #[action(GET, path = "lines/{line}")]
//!     pub async fn live(_ctx: &Ctx, #[path] line: i64) -> Result<i64, ApiError> { Ok(line) }
//! }
//!
//! #[actions(set = Totals)]
//! impl Board {
//!     #[action(GET, path = "lines/{code}")]
//!     pub async fn totals(_ctx: &Ctx, #[path] code: i64) -> Result<i64, ApiError> { Ok(code) }
//! }
//! // error: the actions `live` (set `Live`) and `totals` (set `Totals`) of `Board` both answer GET at `lines/{code}` (on the list): give one another `path` or another method
//! ```
//!
//! A set given twice:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions};
//! # use zeste::api::{ApiError, Ctx};
//! #[derive(View)]
//! #[view(path = "board", actions(Live, Live))]
//! #[rule(anyone)]
//! pub struct Board;
//!
//! #[actions(set = Live)]
//! impl Board {
//!     #[action(GET)]
//!     pub async fn live(_ctx: &Ctx) -> Result<i64, ApiError> { Ok(1) }
//! }
//! // error: the action set `Live` is listed twice: give each set once
//! ```
//!
//! A set of another host:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions};
//! # use zeste::api::{ApiError, Ctx};
//! #[derive(View)]
//! #[view(path = "board", actions(Live))]
//! #[rule(anyone)]
//! pub struct Board;
//!
//! #[derive(View)]
//! #[view(path = "other")]
//! #[rule(anyone)]
//! pub struct Other;
//!
//! #[actions(set = Live)]
//! impl Other {
//!     #[action(GET)]
//!     pub async fn live(_ctx: &Ctx) -> Result<i64, ApiError> { Ok(1) }
//! }
//!
//! #[actions]
//! impl Other {
//!     #[action(GET)]
//!     pub async fn other(_ctx: &Ctx) -> Result<i64, ApiError> { Ok(1) }
//! }
//! // error: `Live` is not an action set of `Board`
//! ```
//!
//! An anonymous block beside the sets, and both keys on a resource:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions};
//! # use zeste::api::{ApiError, Ctx};
//! #[derive(View)]
//! #[view(path = "board", actions(Live))]
//! #[rule(anyone)]
//! pub struct Board;
//!
//! #[actions(set = Live)]
//! impl Board {
//!     #[action(GET)]
//!     pub async fn live(_ctx: &Ctx) -> Result<i64, ApiError> { Ok(1) }
//! }
//!
//! #[actions]
//! impl Board {
//!     #[action(GET)]
//!     pub async fn totals(_ctx: &Ctx) -> Result<i64, ApiError> { Ok(2) }
//! }
//! // error: `Board` lists action sets (`actions(..)`) and has an anonymous `#[actions] impl Board` block: it has one or the other. Name the block, `#[actions(set = Name)]`, and list it
//! ```
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer, actions};
//! # use zeste::api::{ApiError, Ctx};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_spot")]
//! # pub struct Spot { pub id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Spot)]
//! # pub struct SpotOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = Spot, path = "spots", out = SpotOut, actions, actions(Scans))]
//! #[rule(anyone)]
//! pub struct SpotResource;
//!
//! #[actions(set = Scans)]
//! impl SpotResource {
//!     #[action(POST)]
//!     pub async fn upload(_ctx: &Ctx, spot: Spot) -> Result<i64, ApiError> { Ok(spot.id) }
//! }
//! // error: `actions` is given twice: a resource has its anonymous `#[actions]` block (`actions`) or its action sets (`actions(Scans, Options)`), not both; name the block, `#[actions(set = Name)]`, and list it
//! ```
//!
//! A key `#[actions]` does not know, and `actions` alone on a view:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions};
//! # use zeste::api::{ApiError, Ctx};
//! #[derive(View)]
//! #[view(path = "board")]
//! #[rule(anyone)]
//! pub struct Board;
//!
//! #[actions(name = Live)]
//! impl Board {
//!     #[action(GET)]
//!     pub async fn live(_ctx: &Ctx) -> Result<i64, ApiError> { Ok(1) }
//! }
//! // error: unknown key: expected `set = Name`: a named set of the host's actions, which it lists (`#[resource(.., actions(Name))]`)
//! ```
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions};
//! # use zeste::api::{ApiError, Ctx};
//! #[derive(View)]
//! #[view(path = "board", actions)]
//! #[rule(anyone)]
//! pub struct Board;
//!
//! #[actions]
//! impl Board {
//!     #[action(GET)]
//!     pub async fn live(_ctx: &Ctx) -> Result<i64, ApiError> { Ok(1) }
//! }
//! // error: a view's actions are its `#[actions]` block's without a key: `actions(..)` lists its action sets (`actions(Live, Totals)`)
//! ```
