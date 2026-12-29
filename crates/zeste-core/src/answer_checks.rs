//! The compile errors of an action's answer and body, which the OpenAPI
//! document describes from their types, as doctests: a baseline that
//! compiles, then each mistake. Hidden from the documentation;
//! `tests/errors.rs` holds each to its `// error:` comment.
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
//! /// What `geolocate` answers.
//! #[derive(serde::Serialize, zeste::JsonSchema)]
//! pub struct Geocoded { pub lat: f64, pub lng: f64 }
//!
//! /// What it reads.
//! #[derive(serde::Deserialize, zeste::JsonSchema)]
//! pub struct Address { pub street: String, pub city: Option<String> }
//!
//! #[actions]
//! impl SpotResource {
//!     #[action(POST)]
//!     pub async fn geolocate(_ctx: &Ctx, #[body] _address: Address) -> Result<Geocoded, ApiError> {
//!         Ok(Geocoded { lat: 0.0, lng: 0.0 })
//!     }
//!
//!     /// Any JSON, said so.
//!     #[action(POST)]
//!     pub async fn echo(
//!         _ctx: &Ctx,
//!         #[body] body: zeste::api::AnyJson,
//!     ) -> Result<zeste::api::AnyJson, ApiError> {
//!         Ok(body)
//!     }
//! }
//! ```
//!
//! An answer whose type has no schema (serde's derive only):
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
//! #[derive(serde::Serialize)]
//! pub struct Geocoded { pub lat: f64, pub lng: f64 }
//!
//! #[actions]
//! impl SpotResource {
//!     #[action(GET)]
//!     pub async fn geolocate(_ctx: &Ctx) -> Result<Geocoded, ApiError> {
//!         Ok(Geocoded { lat: 0.0, lng: 0.0 })
//!     }
//! }
//! // error: `Geocoded` has no JSON schema
//! ```
//!
//! Events answered by an action not marked `sse`:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer, actions};
//! # use zeste::api::{ApiError, Ctx, Sse};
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
//!     pub async fn live(_ctx: &Ctx) -> Result<Sse<i64>, ApiError> {
//!         Err(ApiError::NotFound)
//!     }
//! }
//! // error: the action `live` answers events (`Sse<T>`): mark it `#[action(GET, sse)]`
//! ```
//!
//! An `sse` action that answers JSON:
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
//!     #[action(GET, sse)]
//!     pub async fn live(_ctx: &Ctx) -> Result<Vec<i64>, ApiError> {
//!         Ok(vec![1, 2])
//!     }
//! }
//! // error: an `sse` action answers `Sse<T>`, its events as they come: `Vec<i64>` is not one
//! ```
//!
//! An answer of any JSON, unsaid:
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
//!     #[action(GET)]
//!     pub async fn raw(_ctx: &Ctx) -> Result<Json, ApiError> {
//!         Ok(Json(zeste::db::serde_json::Value::Null))
//!     }
//! }
//! // error: the action `raw` answers any JSON (`serde_json::Value`), which the OpenAPI document cannot describe: answer a type that derives `JsonSchema`, or say it is free-form with `zeste::api::AnyJson`
//! ```
//!
//! A body whose type has no schema:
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
//! #[derive(serde::Deserialize)]
//! pub struct Address { pub street: String }
//!
//! #[actions]
//! impl SpotResource {
//!     #[action(POST)]
//!     pub async fn geolocate(_ctx: &Ctx, #[body] _address: Address) -> Result<i64, ApiError> {
//!         Ok(0)
//!     }
//! }
//! // error: Address` has no JSON schema
//! ```
//!
//! A body of any JSON, unsaid:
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
//!     #[action(POST)]
//!     pub async fn hook(_ctx: &Ctx, #[body] _body: Json) -> Result<i64, ApiError> {
//!         Ok(0)
//!     }
//! }
//! // error: the action `hook` reads any JSON (`serde_json::Value`), which the OpenAPI document cannot describe: read a type that derives `Deserialize` and `JsonSchema`, or say it is free-form with `zeste::api::AnyJson`
//! ```
//!
//! The raw body, by its name:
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
//!     #[action(POST)]
//!     pub async fn hook(_ctx: &Ctx, body: Json) -> Result<i64, ApiError> {
//!         Ok(0)
//!     }
//! }
//! // error: an action reads its body as a type: `#[body] body: MyBody` (a struct that derives `Deserialize` and `zeste::JsonSchema`), or `#[body] body: zeste::api::AnyJson` for any JSON
//! ```
//!
//! An answer the document cannot name:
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
//!     #[action(GET)]
//!     pub async fn count(_ctx: &Ctx) -> Result<impl serde::Serialize, ApiError> {
//!         Ok(0)
//!     }
//! }
//! // error: an action returns `Result<T, ApiError>`, `T` written: its answer is described in the OpenAPI document from its type
//! ```
//!
//! A field read by a function, without saying what it reads:
//!
//! ```compile_fail
//! # fn number<'de, D: serde::Deserializer<'de>>(d: D) -> Result<i64, D::Error> { serde::Deserialize::deserialize(d) }
//! #[derive(serde::Deserialize, zeste::JsonSchema)]
//! pub struct Moved {
//!     #[serde(deserialize_with = "number")]
//!     pub minutes: i64,
//!     // error: `#[serde(deserialize_with)]` reads this field as its function does, which the derive cannot see: say what it reads with `#[schema(as = Type)]`
//! }
//! ```
//!
//! ## Deletions
//!
//! A deletion says what it answers, and its hook gives it:
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # use zeste::api::{ApiError, Ctx};
//! # use zeste::api::resource::{Deleted, Writes};
//! # use zeste::api::delete::{Consequences, SafeDelete, safe_delete};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_spot")]
//! # pub struct Spot { pub id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Spot)]
//! # pub struct SpotOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = Spot, path = "spots", out = SpotOut, hooks,
//!            delete(answer = Consequences), parameters(SafeDelete))]
//! #[rule(anyone)]
//! pub struct SpotResource;
//!
//! impl Writes for SpotResource {
//!     async fn deleting(ctx: &Ctx, id: i64) -> Result<Deleted<Consequences>, ApiError> {
//!         safe_delete::<SpotResource>(ctx, id).await
//!     }
//! }
//! ```
//!
//! An answer without the hook that gives it:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_spot")]
//! # pub struct Spot { pub id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Spot)]
//! # pub struct SpotOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = Spot, path = "spots", out = SpotOut,
//!            delete(answer = zeste::api::delete::Consequences))]
//! #[rule(anyone)]
//! pub struct SpotResource;
//! // error: a deletion that answers `zeste::api::delete::Consequences` is written in `Writes::deleting`: add `hooks` and write it
//! ```
//!
//! An answer that has no schema:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # use zeste::api::{ApiError, Ctx};
//! # use zeste::api::resource::{Deleted, Writes};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_spot")]
//! # pub struct Spot { pub id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Spot)]
//! # pub struct SpotOut { pub id: Option<i64> }
//! #[derive(serde::Serialize)]
//! pub struct Gone { pub count: i64 }
//!
//! #[derive(Resource)]
//! #[resource(model = Spot, path = "spots", out = SpotOut, hooks, delete(answer = Gone))]
//! #[rule(anyone)]
//! pub struct SpotResource;
//! // error: a deletion cannot answer `Gone`: it has no JSON schema
//!
//! impl Writes for SpotResource {
//!     async fn deleting(_ctx: &Ctx, _id: i64) -> Result<Deleted<Gone>, ApiError> {
//!         Ok(Deleted { body: Gone { count: 1 }, simulated: false })
//!     }
//! }
//! ```
//!
//! An answer said, and the default hook kept (`impl Writes for
//! SpotResource {}` with `hooks`), which answers nothing: a `const`
//! assertion of the default hook, told when the application is built
//! (`cargo build`), not by `cargo check`, which does not instantiate the
//! hook: "a resource whose deletion answers a body (`delete(answer = ..)`)
//! writes `Writes::deleting`, which gives it".
