//! The compile errors of views and endpoints ([`crate::api::view`]), and
//! of the paths of actions, as doctests: a baseline that compiles, then
//! each mistake, which must not. Hidden from the documentation;
//! `tests/errors.rs` holds each to its `// error:` comment.
//!
//! The baseline: a view of two methods on its own path and a segment, an
//! endpoint, a resource's action with a segment.
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::{View, actions, endpoint};
//! # use zeste::api::{ApiError, Ctx};
//! /// The railway's figures.
//! #[derive(View)]
//! #[view(path = "dashboard", title = "Figures")]
//! #[rule(staff)]
//! #[rule(authenticated, actions(summary))]
//! pub struct Dashboard;
//!
//! #[actions]
//! impl Dashboard {
//!     /// Today's figures.
//!     #[action(GET, path = "")]
//!     pub async fn summary(_ctx: &Ctx) -> Result<i64, ApiError> {
//!         Ok(3)
//!     }
//!
//!     /// Computes them again.
//!     #[action(POST, path = "", status = 202)]
//!     pub async fn refresh(_ctx: &Ctx) -> Result<bool, ApiError> {
//!         Ok(true)
//!     }
//!
//!     /// One line's.
//!     #[action(GET, path = "lines/{line}")]
//!     pub async fn line(_ctx: &Ctx, #[path] line: i64) -> Result<i64, ApiError> {
//!         Ok(line)
//!     }
//! }
//!
//! /// A line's name.
//! #[derive(View)]
//! #[view(path = "lines/{line}")]
//! #[rule(anyone)]
//! pub struct LineView;
//!
//! #[actions]
//! impl LineView {
//!     #[action(GET)]
//!     pub async fn name(_ctx: &Ctx, #[path] line: i64) -> Result<String, ApiError> {
//!         Ok(line.to_string())
//!     }
//! }
//!
//! /// The payments' provider calls it.
//! #[endpoint(POST, path = "payments/webhook", rule(anyone), title = "Payments")]
//! pub async fn webhook(_ctx: &Ctx, #[body] event: zeste::api::AnyJson) -> Result<zeste::api::AnyJson, ApiError> {
//!     Ok(event)
//! }
//!
//! let api = zeste::api::Api::new("figures")
//!     .view::<Dashboard>()
//!     .view::<LineView>()
//!     .endpoint(webhook);
//! assert_eq!(api.views().len(), 3);
//! ```
//!
//! A segment of the path that no argument reads:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions, endpoint};
//! # use zeste::api::{ApiError, Ctx};
//! #[derive(View)]
//! #[view(path = "dashboard")]
//! #[rule(staff)]
//! pub struct Dashboard;
//!
//! #[actions]
//! impl Dashboard {
//!     #[action(GET, path = "lines/{line}")]
//!     pub async fn line(_ctx: &Ctx) -> Result<i64, ApiError> {
//!         Ok(0)
//!     }
//! }
//! // error: the segment `{line}` of the action `line`'s path is read by no argument: add `#[path] line: …`
//! ```
//!
//! A `#[path]` argument that names no segment:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions, endpoint};
//! # use zeste::api::{ApiError, Ctx};
//! #[derive(View)]
//! #[view(path = "dashboard")]
//! #[rule(staff)]
//! pub struct Dashboard;
//!
//! #[actions]
//! impl Dashboard {
//!     #[action(GET, path = "lines")]
//!     pub async fn line(_ctx: &Ctx, #[path] line: i64) -> Result<i64, ApiError> {
//!         Ok(line)
//!     }
//! }
//! // error: `#[path] line`: the action `line` has no segment `{line}`, in its path nor in its view's
//! ```
//!
//! A segment of the view's path that an action does not read:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions, endpoint};
//! # use zeste::api::{ApiError, Ctx};
//! #[derive(View)]
//! #[view(path = "lines/{line}")]
//! #[rule(staff)]
//! pub struct LineView;
//!
//! #[actions]
//! impl LineView {
//!     #[action(GET, path = "")]
//!     pub async fn summary(_ctx: &Ctx) -> Result<i64, ApiError> {
//!         Ok(0)
//!     }
//! }
//! // error: the action `summary` does not read every segment of `LineView`'s path: each `{name}` of `#[view(path = …)]` is an argument `#[path] name: …` of each action
//! ```
//!
//! A segment as an `Option`: a segment is always there:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions, endpoint};
//! # use zeste::api::{ApiError, Ctx};
//! #[derive(View)]
//! #[view(path = "dashboard")]
//! #[rule(staff)]
//! pub struct Dashboard;
//!
//! #[actions]
//! impl Dashboard {
//!     #[action(GET, path = "lines/{line}")]
//!     pub async fn line(_ctx: &Ctx, #[path] line: Option<i64>) -> Result<i64, ApiError> {
//!         Ok(0)
//!     }
//! }
//! // error: a segment of the path is always there: `#[path]` is not an `Option`
//! ```
//!
//! What is not a path: half a segment, a leading `/`:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions, endpoint};
//! # use zeste::api::{ApiError, Ctx};
//! #[derive(View)]
//! #[view(path = "dashboard")]
//! #[rule(staff)]
//! pub struct Dashboard;
//!
//! #[actions]
//! impl Dashboard {
//!     #[action(GET, path = "lines/{line")]
//!     pub async fn line(_ctx: &Ctx) -> Result<i64, ApiError> {
//!         Ok(0)
//!     }
//! }
//! // error: `lines/{line` is not a path: `{line` is half a segment: a segment is a whole part, `{name}`
//! ```
//!
//!
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions, endpoint};
//! # use zeste::api::{ApiError, Ctx};
//! #[derive(View)]
//! #[view(path = "/dashboard")]
//! #[rule(staff)]
//! pub struct Dashboard;
//! // error: `/dashboard` is not a path: it has an empty part. A path is its parts joined by `/`, without a leading or a trailing one, a segment written `{name}` (`lines/{line}`)
//! ```
//!
//! Two actions of one method at one place:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions, endpoint};
//! # use zeste::api::{ApiError, Ctx};
//! #[derive(View)]
//! #[view(path = "dashboard")]
//! #[rule(staff)]
//! pub struct Dashboard;
//!
//! #[actions]
//! impl Dashboard {
//!     #[action(GET, path = "")]
//!     pub async fn summary(_ctx: &Ctx) -> Result<i64, ApiError> {
//!         Ok(0)
//!     }
//!
//!     #[action(GET, path = "")]
//!     pub async fn figures(_ctx: &Ctx) -> Result<i64, ApiError> {
//!         Ok(1)
//!     }
//! }
//! // error: the actions `summary` and `figures` both answer GET at the view's own path: give one another `path` or another method
//! ```
//!
//! Two actions of one name, even of two methods: a request finds its
//! action by name (the `PATCH` would run the `GET`'s function):
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions, endpoint};
//! # use zeste::api::{ApiError, Ctx};
//! #[derive(View)]
//! #[view(path = "project")]
//! #[rule(staff)]
//! pub struct Project;
//!
//! #[actions]
//! impl Project {
//!     #[action(GET, name = "options")]
//!     pub async fn get_options(_ctx: &Ctx) -> Result<i64, ApiError> {
//!         Ok(0)
//!     }
//!
//!     #[action(PATCH, name = "options")]
//!     pub async fn set_options(_ctx: &Ctx) -> Result<i64, ApiError> {
//!         Ok(1)
//!     }
//! }
//! // error: two actions are named `options` (GET and PATCH): a request finds its action by name, and the name is its rules' and its operationId's. Name this one otherwise; both may answer at one path: `#[action(PATCH, path = "options")]` on a function of another name
//! ```
//!
//! An object on a view's action: a view has none:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions, endpoint};
//! # use zeste::api::{ApiError, Ctx};
//! #[derive(View)]
//! #[view(path = "dashboard")]
//! #[rule(staff)]
//! pub struct Dashboard;
//!
//! pub struct Line;
//!
//! #[actions]
//! impl Dashboard {
//!     #[action(GET)]
//!     pub async fn line(_ctx: &Ctx, line: Line) -> Result<i64, ApiError> {
//!         Ok(0)
//!     }
//! }
//! // error: `Line` is not this action's object
//! ```
//!
//! A view's `cached` action that does not name what it reads:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions, endpoint};
//! # use zeste::api::{ApiError, Ctx};
//! #[derive(View)]
//! #[view(path = "dashboard")]
//! #[rule(staff)]
//! pub struct Dashboard;
//!
//! #[actions]
//! impl Dashboard {
//!     #[action(GET, path = "", cached)]
//!     pub async fn summary(_ctx: &Ctx) -> Result<i64, ApiError> {
//!         Ok(0)
//!     }
//! }
//! // error: the action `summary` of a view is `cached` without its models: say the models whose tables its answer reads, `cached(Line, Station)`, so that a write to one makes it stale
//! ```
//!
//! On a resource, an action at its list's path:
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
//!     #[action(GET, path = "")]
//!     pub async fn all(_ctx: &Ctx) -> Result<i64, ApiError> {
//!         Ok(0)
//!     }
//! }
//! // error: the action `all` has an empty path, which on a resource is its list's or its object's: `path = ""` is for a view's action
//! ```
//!
//! On a resource, a list action whose path starts where an object's `{id}` is:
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
//!     #[action(GET, path = "{code}/near")]
//!     pub async fn near(_ctx: &Ctx, #[path] code: String) -> Result<String, ApiError> {
//!         Ok(code)
//!     }
//! }
//! // error: the action `near`'s path starts with a segment, which on a resource is where an object's `{id}` is: start it with a text (`path = "by_code/{code}"`)
//! ```
//!
//! On a resource, a detail action's segment named `id`:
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
//!     #[action(GET, path = "near/{id}")]
//!     pub async fn near(_ctx: &Ctx, spot: Spot, #[path] id: i64) -> Result<i64, ApiError> {
//!         Ok(spot.id + id)
//!     }
//! }
//! // error: the action `near` names a segment `{id}`, which a resource's object already has in its path: name it otherwise
//! ```
//!
//! A rule that names an action the view does not have:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions, endpoint};
//! # use zeste::api::{ApiError, Ctx};
//! #[derive(View)]
//! #[view(path = "dashboard")]
//! #[rule(staff, actions(sumary))]
//! pub struct Dashboard;
//!
//! #[actions]
//! impl Dashboard {
//!     #[action(GET, path = "")]
//!     pub async fn summary(_ctx: &Ctx) -> Result<i64, ApiError> {
//!         Ok(0)
//!     }
//! }
//! // error: a rule of `Dashboard` names `sumary`: the view has no such action
//! ```
//!
//! A view without an `#[actions]` block:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions, endpoint};
//! # use zeste::api::{ApiError, Ctx};
//! #[derive(View)]
//! #[view(path = "dashboard")]
//! #[rule(staff)]
//! pub struct Dashboard;
//! // error: `Dashboard` has no actions
//! ```
//!
//! A view whose block has no action:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions, endpoint};
//! # use zeste::api::{ApiError, Ctx};
//! #[derive(View)]
//! #[view(path = "dashboard")]
//! #[rule(staff)]
//! pub struct Dashboard;
//!
//! #[actions]
//! impl Dashboard {}
//! // error: the view `Dashboard` has no actions: write them in its `#[actions] impl Dashboard` block, each an `async fn` marked `#[action(GET)]`, `#[action(POST)]`…
//! ```
//!
//! A rule that gives a mode: a view has none:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions, endpoint};
//! # use zeste::api::{ApiError, Ctx};
//! #[derive(View)]
//! #[view(path = "dashboard")]
//! #[rule(staff, mode = 1)]
//! pub struct Dashboard;
//! // error: a view has no modes: its rules say who may run which action, and its actions read who asks from `ctx.user`
//! ```
//!
//! A view without a rule:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions, endpoint};
//! # use zeste::api::{ApiError, Ctx};
//! #[derive(View)]
//! #[view(path = "dashboard")]
//! pub struct Dashboard;
//! // error: a view has at least one #[rule(..)]: nobody can call it otherwise
//! ```
//!
//! A view without a path:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions, endpoint};
//! # use zeste::api::{ApiError, Ctx};
//! #[derive(View)]
//! #[rule(staff)]
//! pub struct Dashboard;
//! // error: missing #[view(path = "…")]: the view's URL
//! ```
//!
//! A key `#[view(..)]` does not have:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions, endpoint};
//! # use zeste::api::{ApiError, Ctx};
//! #[derive(View)]
//! #[view(path = "dashboard", model = Line)]
//! #[rule(staff)]
//! pub struct Dashboard;
//! // error: unknown key: expected `path = "…"`, `title = "…"`, `parameters(..)`, `options(..)`, `throttle(..)` or `actions(..)`
//! ```
//!
//! `#[actions]` on a type that is neither a resource nor a view:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions, endpoint};
//! # use zeste::api::{ApiError, Ctx};
//! pub struct Plain;
//!
//! #[actions]
//! impl Plain {
//!     #[action(GET)]
//!     pub async fn figures(_ctx: &Ctx) -> Result<i64, ApiError> {
//!         Ok(0)
//!     }
//! }
//! // error: `Plain` is not a resource
//! ```
//!
//! An endpoint without its method:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions, endpoint};
//! # use zeste::api::{ApiError, Ctx};
//! #[endpoint(path = "payments/webhook", rule(anyone))]
//! pub async fn webhook(_ctx: &Ctx) -> Result<i64, ApiError> {
//!     Ok(0)
//! }
//! // error: an action says its method: GET, POST, PUT, PATCH or DELETE
//! ```
//!
//! An endpoint without its path:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions, endpoint};
//! # use zeste::api::{ApiError, Ctx};
//! #[endpoint(POST, rule(anyone))]
//! pub async fn webhook(_ctx: &Ctx) -> Result<i64, ApiError> {
//!     Ok(0)
//! }
//! // error: an endpoint says its URL: `path = "…"`
//! ```
//!
//! An endpoint without a rule:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions, endpoint};
//! # use zeste::api::{ApiError, Ctx};
//! #[endpoint(POST, path = "payments/webhook")]
//! pub async fn webhook(_ctx: &Ctx) -> Result<i64, ApiError> {
//!     Ok(0)
//! }
//! // error: an endpoint has at least one `rule(..)`: nobody can call it otherwise
//! ```
//!
//! An endpoint's rule that names actions: it has one:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions, endpoint};
//! # use zeste::api::{ApiError, Ctx};
//! #[endpoint(POST, path = "payments/webhook", rule(anyone, actions(webhook)))]
//! pub async fn webhook(_ctx: &Ctx) -> Result<i64, ApiError> {
//!     Ok(0)
//! }
//! // error: an endpoint has one action: its rules name none
//! ```
//!
//! An endpoint given another name: its name is its function's:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions, endpoint};
//! # use zeste::api::{ApiError, Ctx};
//! #[endpoint(POST, path = "payments/webhook", name = "hook", rule(anyone))]
//! pub async fn webhook(_ctx: &Ctx) -> Result<i64, ApiError> {
//!     Ok(0)
//! }
//! // error: an endpoint's name is its function's: what its rules and its hooks see
//! ```
//!
//! An empty title (a view's, an endpoint's, a resource's `title` or
//! `one`): zeste makes one when none is given.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions, endpoint};
//! # use zeste::api::{ApiError, Ctx};
//! #[derive(View)]
//! #[view(path = "dashboard", title = "")]
//! #[rule(staff)]
//! pub struct Dashboard;
//! // error: an empty title: leave it out, and zeste makes one from the path
//! ```
//!
//! A name zeste reads on every route, a view's included:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{View, actions};
//! # use zeste::api::{ApiError, Ctx};
//! #[derive(View)]
//! #[view(path = "figures")]
//! #[rule(anyone)]
//! pub struct Figures;
//!
//! #[actions]
//! impl Figures {
//!     #[action(GET)]
//!     pub async fn list(_ctx: &Ctx, #[query] nocache: Option<bool>) -> Result<bool, ApiError> {
//!         Ok(nocache.is_some())
//!     }
//! }
//! // error: the action `list` reads the `#[query]` parameter `nocache` twice, or under a name zeste reads itself (on a view: no_cache, nocache, and lang with the feature `i18n`): give it another with `#[query(name = "…")]`
//! ```
//!
//! The same in its `parameters(..)`:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Parameters, View, actions};
//! # use zeste::api::{ApiError, Ctx};
//! #[derive(Debug, Parameters)]
//! pub struct Fresh { pub nocache: Option<bool> }
//!
//! #[derive(View)]
//! #[view(path = "figures", parameters(Fresh))]
//! #[rule(anyone)]
//! pub struct Figures;
//!
//! #[actions]
//! impl Figures {
//!     #[action(GET)]
//!     pub async fn list(ctx: &Ctx) -> Result<bool, ApiError> {
//!         Ok(ctx.parameters::<Fresh>().nocache.is_some())
//!     }
//! }
//! // error: `Figures` reads two query parameters named `nocache`: among its `parameters(..)` and zeste's own on a view (no_cache, nocache, and lang with the feature `i18n`)
//! ```
