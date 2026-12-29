//! The compile errors of an action that answers a file
//! (`Result<Download, ApiError>`), and of a route's body limit
//! (`body_limit = "…"`), and of an action that reads its body as it comes
//! (`Uploads`, `parts(..)`), as doctests: a baseline that compiles, then
//! each mistake. Hidden from the documentation; `tests/errors.rs` holds
//! each to its `// error:` comment.
//!
//! A file stored, one made in memory, one of a declared type:
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer, actions};
//! # use zeste::api::{ApiError, Ctx, Download};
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
//!     #[action(GET, file = "application/pdf")]
//!     pub async fn plan(spot: Spot) -> Result<Download, ApiError> {
//!         Ok(Download::stored(format!("spots/{}/plan.pdf", spot.id)).attachment())
//!     }
//!
//!     #[action(GET, file = "text/csv")]
//!     pub async fn table(_ctx: &Ctx) -> Result<Download, ApiError> {
//!         Ok(Download::bytes("text/csv", b"id\n1\n".to_vec()).named("spots.csv"))
//!     }
//! }
//! ```
//!
//! A file action `cached`:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer, actions};
//! # use zeste::api::{ApiError, Ctx, Download};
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
//!     #[action(GET, cached)]
//!     pub async fn plan(spot: Spot) -> Result<Download, ApiError> {
//!         Ok(Download::stored(format!("spots/{}/plan.pdf", spot.id)))
//!     }
//! }
//! // error: an action that answers a file is not cached by zeste: its `ETag` and `304` are the storage's; remove `cached`
//! ```
//!
//! A file action marked `sse`:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer, actions};
//! # use zeste::api::{ApiError, Ctx, Download};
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
//!     pub async fn plan(spot: Spot) -> Result<Download, ApiError> {
//!         Ok(Download::stored(format!("spots/{}/plan.pdf", spot.id)))
//!     }
//! }
//! // error: an action that answers a file (`Download`) does not send events: remove `sse`
//! ```
//!
//! `file = "…"` on an action that answers JSON:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer, actions};
//! # use zeste::api::{ApiError, Ctx, Download};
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
//!     #[action(GET, file = "application/pdf")]
//!     pub async fn count(_ctx: &Ctx) -> Result<i64, ApiError> {
//!         Ok(1)
//!     }
//! }
//! // error: `file = "…"` is the type of the file an action answers: the action `count` answers no file, its return type is not `Result<Download, ApiError>`
//! ```
//!
//! A type that is not one:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer, actions};
//! # use zeste::api::{ApiError, Ctx, Download};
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
//!     #[action(GET, file = "pdf")]
//!     pub async fn plan(spot: Spot) -> Result<Download, ApiError> {
//!         Ok(Download::stored(format!("spots/{}/plan.pdf", spot.id)))
//!     }
//! }
//! // error: `file = "pdf"` is not a media type: write it `type/subtype` (`application/pdf`, `text/csv`, `image/*`)
//! ```
//!
//! A file under another name, which the derive cannot tell from JSON:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer, actions};
//! # use zeste::api::{ApiError, Ctx, Download};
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
//! pub type Plan = Download;
//!
//! #[actions]
//! impl SpotResource {
//!     #[action(GET)]
//!     pub async fn plan(spot: Spot) -> Result<Plan, ApiError> {
//!         Ok(Download::stored(format!("spots/{}/plan.pdf", spot.id)))
//!     }
//! }
//! // error: the action `plan` answers a file under another name: write its return type `Result<Download, ApiError>`, zeste then sends it as a file
//! ```
//!
//! A body limit that is not a size:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer, actions};
//! # use zeste::api::{ApiError, Ctx, Download};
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
//!     #[action(POST, body_limit = "2 GB")]
//!     pub async fn upload(_ctx: &Ctx) -> Result<i64, ApiError> {
//!         Ok(1)
//!     }
//! }
//! // error: `body_limit = "2 GB"` is not a size: write a number of bytes, or of KiB, MiB or GiB (`"64 MiB"`, `"2 GiB"`), more than 0
//! ```
//!
//! A resource's, none at all:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::Serializer;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_spot")]
//! # pub struct Spot { pub id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Spot)]
//! # pub struct SpotOut { pub id: Option<i64> }
//! #[derive(zeste::Resource)]
//! #[resource(model = Spot, path = "spots", out = SpotOut, body_limit = "0 MiB")]
//! #[rule(anyone)]
//! pub struct SpotResource;
//! // error: `body_limit = "0 MiB"` is not a size: write a number of bytes, or of KiB, MiB or GiB (`"64 MiB"`, `"2 GiB"`), more than 0
//! ```
//!
//! An action that reads its body as it comes, its parts named:
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer, actions};
//! # use zeste::api::{ApiError, Ctx, Uploads};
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
//!     #[action(POST, body_limit = "2 GiB", parts(scans = "files", note = "text"))]
//!     pub async fn scans(_spot: Spot, mut uploads: Uploads) -> Result<u64, ApiError> {
//!         let mut size = 0;
//!         while let Some(part) = uploads.next().await? {
//!             size += part.save_to(std::env::temp_dir().join("scan")).await?.size;
//!         }
//!         Ok(size)
//!     }
//! }
//! ```
//!
//! `Uploads` without its parts:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer, actions};
//! # use zeste::api::{ApiError, Ctx, Uploads};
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
//!     pub async fn scans(_uploads: Uploads) -> Result<u64, ApiError> {
//!         Ok(0)
//!     }
//! }
//! // error: the action `scans` reads `Uploads`: say its parts, `parts(scans = "files", note = "text")`, or `parts(*)` for any, which the OpenAPI document describes
//! ```
//!
//! Parts without `Uploads`:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer, actions};
//! # use zeste::api::{ApiError, Ctx, Uploads};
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
//!     #[action(POST, parts(*))]
//!     pub async fn scans(_ctx: &Ctx) -> Result<u64, ApiError> {
//!         Ok(0)
//!     }
//! }
//! // error: `parts(..)` are the parts an action reads with `Uploads`: the action `scans` has no argument `uploads: Uploads`
//! ```
//!
//! `Uploads` and `#[body]`:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer, actions};
//! # use zeste::api::{ApiError, Ctx, Uploads};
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
//!     #[action(POST, parts(*))]
//!     pub async fn scans(#[body] _note: String, _uploads: Uploads) -> Result<u64, ApiError> {
//!         Ok(0)
//!     }
//! }
//! // error: an action reads its body once: `Uploads` reads it as it comes, `#[body]` reads it whole; keep one
//! ```
//!
//! `Uploads` on a GET:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer, actions};
//! # use zeste::api::{ApiError, Ctx, Uploads};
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
//!     #[action(GET, parts(*))]
//!     pub async fn scans(_uploads: Uploads) -> Result<u64, ApiError> {
//!         Ok(0)
//!     }
//! }
//! // error: an action that reads `Uploads` is a POST, a PUT or a PATCH: a GET has no body
//! ```
//!
//! A part of a kind zeste does not know:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer, actions};
//! # use zeste::api::{ApiError, Ctx, Uploads};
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
//!     #[action(POST, parts(scans = "pdf"))]
//!     pub async fn scans(_uploads: Uploads) -> Result<u64, ApiError> {
//!         Ok(0)
//!     }
//! }
//! // error: a part is "file", "files", "text" or "texts", not "pdf"
//! ```
