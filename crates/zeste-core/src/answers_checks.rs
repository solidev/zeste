//! The compile errors of `answers(..)` on an action or a resource, the refusals it says
//! it may answer, as doctests: a baseline that compiles, then each mistake.
//! Hidden from the documentation; `tests/errors.rs` holds each to its
//! `// error:` comment.
//!
//! A resource's action and a view's, their statuses bare (zeste's
//! `Error`) or typed, one replacing zeste's own `404`:
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer, actions};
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
//! #[derive(serde::Serialize, zeste::JsonSchema)]
//! pub struct CompileErrors { pub lines: Vec<String> }
//! #[derive(serde::Serialize, zeste::JsonSchema)]
//! pub struct Missing { pub detail: String, pub missing: Vec<String> }
//! #[actions]
//! impl SpotResource {
//!     #[action(POST, answers(409, 422 = CompileErrors, 404 = Missing))]
//!     pub async fn close(spot: Spot) -> Result<i64, ApiError> {
//!         Ok(spot.id)
//!     }
//!
//!     #[action(POST, body_limit = "1 MiB", answers(409, 413 = CompileErrors))]
//!     pub async fn note(spot: Spot) -> Result<i64, ApiError> {
//!         Ok(spot.id)
//!     }
//! }
//! #[derive(zeste::View)]
//! #[view(path = "board")]
//! #[rule(anyone)]
//! pub struct Board;
//! #[actions]
//! impl Board {
//!     #[action(POST, path = "", answers(503))]
//!     pub async fn refresh(_ctx: &Ctx) -> Result<bool, ApiError> {
//!         Ok(true)
//!     }
//! }
//! #[zeste::endpoint(POST, path = "board/ping", rule(anyone), answers(409))]
//! pub async fn ping(_ctx: &Ctx) -> Result<bool, ApiError> {
//!     Ok(true)
//! }
//! ```
//!
//! A success named as a refusal:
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
//! # #[derive(Resource)]
//! # #[resource(model = Spot, path = "spots", out = SpotOut, actions)]
//! # #[rule(anyone)]
//! # pub struct SpotResource;
//! #[actions]
//! impl SpotResource {
//!     #[action(POST, answers(201))]
//!     pub async fn close(spot: Spot) -> Result<i64, ApiError> {
//!         Ok(spot.id)
//!     }
//! }
//! // error: `answers(201)`: an action answers its success with `status = …`; `answers(..)` names the refusals it may answer, a 4xx or a 5xx
//! ```
//!
//! A `500`:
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
//! # #[derive(Resource)]
//! # #[resource(model = Spot, path = "spots", out = SpotOut, actions)]
//! # #[rule(anyone)]
//! # pub struct SpotResource;
//! #[actions]
//! impl SpotResource {
//!     #[action(POST, answers(500))]
//!     pub async fn close(spot: Spot) -> Result<i64, ApiError> {
//!         Ok(spot.id)
//!     }
//! }
//! // error: `answers(500)`: every operation may fail with a 500, the document does not list it; name the statuses the action itself refuses with
//! ```
//!
//! A status written twice:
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
//! # #[derive(Resource)]
//! # #[resource(model = Spot, path = "spots", out = SpotOut, actions)]
//! # #[rule(anyone)]
//! # pub struct SpotResource;
//! #[actions]
//! impl SpotResource {
//!     #[action(POST, answers(409, 422, 409))]
//!     pub async fn close(spot: Spot) -> Result<i64, ApiError> {
//!         Ok(spot.id)
//!     }
//! }
//! // error: `answers(..)` names the status 409 twice
//! ```
//!
//! No status:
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
//! # #[derive(Resource)]
//! # #[resource(model = Spot, path = "spots", out = SpotOut, actions)]
//! # #[rule(anyone)]
//! # pub struct SpotResource;
//! #[actions]
//! impl SpotResource {
//!     #[action(POST, answers())]
//!     pub async fn close(spot: Spot) -> Result<i64, ApiError> {
//!         Ok(spot.id)
//!     }
//! }
//! // error: `answers(..)` names the statuses the action may refuse with: `answers(409, 422)`
//! ```
//!
//! A status zeste documents for every action, bare:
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
//! # #[derive(Resource)]
//! # #[resource(model = Spot, path = "spots", out = SpotOut, actions)]
//! # #[rule(anyone)]
//! # pub struct SpotResource;
//! #[actions]
//! impl SpotResource {
//!     #[action(POST, answers(404))]
//!     pub async fn close(spot: Spot) -> Result<i64, ApiError> {
//!         Ok(spot.id)
//!     }
//! }
//! // error: `answers(404)`: zeste documents it for every action; remove it, or give the type of the action `close`'s own body, `404 = MyError`, which replaces zeste's description
//! ```
//!
//! A `413` on an action with its own body limit:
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
//! # #[derive(Resource)]
//! # #[resource(model = Spot, path = "spots", out = SpotOut, actions)]
//! # #[rule(anyone)]
//! # pub struct SpotResource;
//! #[actions]
//! impl SpotResource {
//!     #[action(POST, body_limit = "1 MiB", answers(413))]
//!     pub async fn close(spot: Spot) -> Result<i64, ApiError> {
//!         Ok(spot.id)
//!     }
//! }
//! // error: `answers(413)`: zeste documents it for an action with a `body_limit` of its own or `Uploads`; remove it, or give the type of the action `close`'s own body, `413 = MyError`, which replaces zeste's description
//! ```
//!
//! A `429` on an action with its own throttle:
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
//! # #[derive(Resource)]
//! # #[resource(model = Spot, path = "spots", out = SpotOut, actions)]
//! # #[rule(anyone)]
//! # pub struct SpotResource;
//! #[actions]
//! impl SpotResource {
//!     #[action(POST, throttle(user = "5/minute"), answers(429))]
//!     pub async fn close(spot: Spot) -> Result<i64, ApiError> {
//!         Ok(spot.id)
//!     }
//! }
//! // error: `answers(429)`: zeste documents it for an action with a `throttle(..)` of its own; remove it, or give the type of the action `close`'s own body, `429 = MyError`, which replaces zeste's description
//! ```
//!
//! A `416` on a GET that answers a file:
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
//! # #[derive(Resource)]
//! # #[resource(model = Spot, path = "spots", out = SpotOut, actions)]
//! # #[rule(anyone)]
//! # pub struct SpotResource;
//! #[actions]
//! impl SpotResource {
//!     #[action(GET, answers(416))]
//!     pub async fn plan(spot: Spot) -> Result<zeste::api::Download, ApiError> {
//!         Ok(zeste::api::Download::stored(format!("spots/{}/plan.pdf", spot.id)))
//!     }
//! }
//! // error: `answers(416)`: zeste documents it for a GET that answers a file; remove it, or give the type of the action `plan`'s own body, `416 = MyError`, which replaces zeste's description
//! ```
//!
//! Any JSON as a status's body:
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
//! # #[derive(Resource)]
//! # #[resource(model = Spot, path = "spots", out = SpotOut, actions)]
//! # #[rule(anyone)]
//! # pub struct SpotResource;
//! #[actions]
//! impl SpotResource {
//!     #[action(POST, answers(422 = zeste::db::serde_json::Value))]
//!     pub async fn close(spot: Spot) -> Result<i64, ApiError> {
//!         Ok(spot.id)
//!     }
//! }
//! // error: the action `close` answers any JSON (`serde_json::Value`) with a 422, which the OpenAPI document cannot describe: give a type that derives `JsonSchema`, or say it is free-form with `zeste::api::AnyJson`
//! ```
//!
//! On a resource: what its writes refuse with, in its hooks.
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::{Input, Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_spot")]
//! # pub struct Spot { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Spot)]
//! # pub struct SpotOut { pub id: Option<i64> }
//! # #[derive(Debug, Clone, Input)]
//! # #[input(model = Spot)]
//! # pub struct SpotIn { pub name: Option<String> }
//! #[derive(serde::Serialize, zeste::JsonSchema)]
//! pub struct Held { pub by: String }
//! #[derive(Resource)]
//! #[resource(model = Spot, path = "spots", out = SpotOut, input = SpotIn, delete, answers(409, 422 = Held))]
//! #[rule(anyone)]
//! pub struct SpotResource;
//! ```
//!
//! On a resource that only reads:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Input, Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_spot")]
//! # pub struct Spot { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Spot)]
//! # pub struct SpotOut { pub id: Option<i64> }
//! # #[derive(Debug, Clone, Input)]
//! # #[input(model = Spot)]
//! # pub struct SpotIn { pub name: Option<String> }
//! #[derive(Resource)]
//! #[resource(model = Spot, path = "spots", out = SpotOut, answers(409))]
//! #[rule(anyone)]
//! pub struct SpotResource;
//! // error: `answers(..)` on a resource names what its writes refuse with, and `SpotResource` has no write: give it an `input` or a `delete`, or say it on its action
//! ```
//!
//! A status every write has:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Input, Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_spot")]
//! # pub struct Spot { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Spot)]
//! # pub struct SpotOut { pub id: Option<i64> }
//! # #[derive(Debug, Clone, Input)]
//! # #[input(model = Spot)]
//! # pub struct SpotIn { pub name: Option<String> }
//! #[derive(Resource)]
//! #[resource(model = Spot, path = "spots", out = SpotOut, input = SpotIn, answers(404))]
//! #[rule(anyone)]
//! pub struct SpotResource;
//! // error: `answers(404)`: zeste documents it for every write; remove it, or give the type of the resource `SpotResource`'s own body, `404 = MyError`, which is added to zeste's
//! ```
//!
//! A success, on a resource:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Input, Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_spot")]
//! # pub struct Spot { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Spot)]
//! # pub struct SpotOut { pub id: Option<i64> }
//! # #[derive(Debug, Clone, Input)]
//! # #[input(model = Spot)]
//! # pub struct SpotIn { pub name: Option<String> }
//! #[derive(Resource)]
//! #[resource(model = Spot, path = "spots", out = SpotOut, input = SpotIn, answers(201))]
//! #[rule(anyone)]
//! pub struct SpotResource;
//! // error: `answers(201)`: zeste answers a write's success itself; `answers(..)` names the refusals it may answer, a 4xx or a 5xx
//! ```
