//! The compile errors of typed parameters ([`crate::api::parameters`]),
//! as doctests: a baseline that compiles, then each mistake, which must
//! not. Hidden from the documentation; `cargo test --doc -p zeste` runs
//! them.
//!
//! The baseline: a resource reading its own struct, a shared one
//! (`SafeDelete`), a behaviour's (`Flags`), and a serializer's.
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::api::{ApiError, Ctx};
//! # use zeste::api::resource::{Deleted, Writes};
//! # use zeste::{Parameters, Resource, Serializer};
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_tag")]
//! pub struct Tag { pub id: i64, pub flags: Vec<String> }
//!
//! #[derive(Debug, Clone, Serializer)]
//! #[serializer(model = Tag, parameters(TagParams))]
//! pub struct TagOut { pub id: Option<i64> }
//!
//! #[derive(Parameters)]
//! #[parameters(read_by(TagResource, TagOut))]
//! pub struct TagParams { pub wide: Option<bool> }
//!
//! #[derive(Resource)]
//! #[resource(model = Tag, path = "tags", out = TagOut, hooks,
//!            delete(answer = zeste::api::delete::Consequences),
//!            behaviours(zeste::behaviours::Flags),
//!            parameters(TagParams, zeste::api::delete::SafeDelete))]
//! #[rule(anyone)]
//! pub struct TagResource;
//!
//! impl Writes for TagResource {
//!     async fn deleting(ctx: &Ctx, id: i64) -> Result<Deleted<zeste::api::delete::Consequences>, ApiError> {
//!         zeste::api::delete::safe_delete::<TagResource>(ctx, id).await
//!     }
//! }
//! ```
//!
//! A struct that names a reader which does not list it:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Parameters, Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_tag")]
//! # pub struct Tag { pub id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Tag)]
//! # pub struct TagOut { pub id: Option<i64> }
//! #[derive(Parameters)]
//! #[parameters(read_by(TagResource))]
//! pub struct TagParams { pub wide: Option<bool> }
//!
//! #[derive(Resource)]
//! #[resource(model = Tag, path = "tags", out = TagOut)] // no `parameters(TagParams)`
//! #[rule(anyone)]
//! pub struct TagResource;
//! // error: `TagResource` reads the parameters `TagParams` without listing them
//! ```
//!
//! `safe_delete` for a resource that does not list `SafeDelete`:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::api::{ApiError, Ctx};
//! # use zeste::api::resource::{Deleted, Writes};
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_tag")]
//! # pub struct Tag { pub id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Tag)]
//! # pub struct TagOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = Tag, path = "tags", out = TagOut, hooks,
//!            delete(answer = zeste::api::delete::Consequences))]
//! #[rule(anyone)]
//! pub struct TagResource;
//!
//! impl Writes for TagResource {
//!     async fn deleting(ctx: &Ctx, id: i64) -> Result<Deleted<zeste::api::delete::Consequences>, ApiError> {
//!         zeste::api::delete::safe_delete::<TagResource>(ctx, id).await
//!     }
//! }
//! // error: `TagResource` reads the parameters `SafeDelete` without listing them
//! ```
//!
//! The same name twice on a resource (here a struct's and zeste's own
//! `page`):
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Parameters, Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_tag")]
//! # pub struct Tag { pub id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Tag)]
//! # pub struct TagOut { pub id: Option<i64> }
//! #[derive(Parameters)]
//! pub struct Paging { pub page: Option<i64> }
//!
//! #[derive(Resource)]
//! #[resource(model = Tag, path = "tags", out = TagOut, parameters(Paging))]
//! #[rule(anyone)]
//! pub struct TagResource;
//! // error: `TagResource` reads two query parameters named `page`: among its filters, its `parameters(..)`, its behaviours' and zeste's own (page, page_size, limit, offset, cursor, ordering, search, fields, omit, include, format, export, no_cache, nocache, and lang with the feature `i18n`)
//! ```
//!
//! A parameter read by name:
//!
//! ```compile_fail
//! fn show(ctx: &zeste::api::Ctx) -> bool {
//!     ctx.params.get("show").is_some()
//! }
//! // error: no method named `get` found for struct `QueryParams` in the current scope
//! ```
//!
//! ## The actions a rule names
//!
//! A rule names the resource's operations, its `#[actions]` and its
//! behaviours' actions (`get_flags`):
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_tag")]
//! # pub struct Tag { pub id: i64, pub flags: Vec<String> }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Tag)]
//! # pub struct TagOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = Tag, path = "tags", out = TagOut, actions,
//!            behaviours(zeste::behaviours::Flags))]
//! #[rule(staff, actions(list, retrieve, get_flags, add_flag, count))]
//! pub struct TagResource;
//!
//! #[zeste::actions]
//! impl TagResource {
//!     #[action(GET)]
//!     async fn count() -> Result<i64, zeste::api::ApiError> { Ok(0) }
//! }
//! ```
//!
//! An action no one has (`remove_logo` for `unset_logo`):
//!
//! ```compile_fail
//! # // features: behaviours
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_tag")]
//! # pub struct Tag { pub id: i64, pub flags: Vec<String> }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Tag)]
//! # pub struct TagOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = Tag, path = "tags", out = TagOut,
//!            behaviours(zeste::behaviours::Flags))]
//! #[rule(staff, actions(list, get_flags, remove_logo))]
//! pub struct TagResource;
//! // error: a rule of `TagResource` names `remove_logo`: the resource has no such action (its operations, its `#[actions]`, its behaviours' actions)
//! ```
//!
//! An action of `#[actions]` named by a resource that does not plug them
//! in (no `actions` in `#[resource]`):
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_tag")]
//! # pub struct Tag { pub id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Tag)]
//! # pub struct TagOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = Tag, path = "tags", out = TagOut)]
//! #[rule(staff, actions(list, count))]
//! pub struct TagResource;
//!
//! #[zeste::actions]
//! impl TagResource {
//!     #[action(GET)]
//!     async fn count() -> Result<i64, zeste::api::ApiError> { Ok(0) }
//! }
//! // error: a rule of `TagResource` names `count`: the resource has no such action (its operations, its `#[actions]`, its behaviours' actions)
//! ```
//!
//! A filterset's refused parameter is not also one of its filters: it is
//! either read or answered with a 400.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::FilterSet;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_tag")]
//! # pub struct Tag { pub id: i64, pub kind: String }
//! #[derive(Debug, Default, FilterSet)]
//! #[filterset(model = Tag, refuse(kind))]
//! pub struct TagFilters {
//!     #[filter(path = Tag::kind())]
//!     pub kind: Option<String>,
//! }
//! // error: `kind` is refused and read: a parameter is either a filter or refused, once
//! ```
