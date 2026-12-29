//! The compile errors of throttling ([`crate::api::throttle`]), as
//! doctests: a baseline that compiles, then each mistake, which must not.
//! Hidden from the documentation; `tests/errors.rs` holds each to its
//! `// error:` comment.
//!
//! The baseline: a resource with its own rates, a view in a scope, an
//! action with its own rate, one in a scope, an endpoint taken out, every
//! spelling of a rate.
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer, View, actions, endpoint};
//! # use zeste::api::{ApiError, Ctx};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Station)]
//! # pub struct StationOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = Station, path = "stations", out = StationOut, actions,
//!     throttle(anonymous = "20/minute", user = "200/minute"))]
//! #[rule(anyone)]
//! pub struct StationResource;
//!
//! #[actions]
//! impl StationResource {
//!     #[action(POST, throttle(user = "5/10minutes"))]
//!     pub async fn close(_ctx: &Ctx, station: Station) -> Result<i64, ApiError> {
//!         Ok(station.id)
//!     }
//!
//!     #[action(GET, throttle(scope = "reports"))]
//!     pub async fn report(_ctx: &Ctx) -> Result<i64, ApiError> {
//!         Ok(1)
//!     }
//! }
//!
//! #[derive(View)]
//! #[view(path = "dashboard", throttle(scope = "reports", user = "1/second", anonymous = "100/day"))]
//! #[rule(authenticated)]
//! pub struct Dashboard;
//!
//! #[actions]
//! impl Dashboard {
//!     #[action(GET, path = "")]
//!     pub async fn summary(_ctx: &Ctx) -> Result<i64, ApiError> {
//!         Ok(1)
//!     }
//! }
//!
//! #[endpoint(POST, path = "signals/departed", rule(staff), throttle(none))]
//! pub async fn departed(_ctx: &Ctx) -> Result<i64, ApiError> {
//!     Ok(1)
//! }
//! ```
//!
//! A rate that does not read:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Station)]
//! # pub struct StationOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = Station, path = "stations", out = StationOut, throttle(user = "100/hr"))]
//! #[rule(anyone)]
//! pub struct StationResource;
//! // error: `100/hr` is not a rate: write a number of requests per second, minute, hour or day (`100/hour`), or per a number of them (`5/10minutes`)
//! ```
//!
//! A rate of nothing:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer, actions};
//! # use zeste::api::{ApiError, Ctx};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Station)]
//! # pub struct StationOut { pub id: Option<i64> }
//! # #[derive(Resource)]
//! # #[resource(model = Station, path = "stations", out = StationOut, actions)]
//! # #[rule(anyone)]
//! # pub struct StationResource;
//! #[actions]
//! impl StationResource {
//!     #[action(POST, throttle(user = "0/minute"))]
//!     pub async fn close(_ctx: &Ctx, station: Station) -> Result<i64, ApiError> {
//!         Ok(station.id)
//!     }
//! }
//! // error: `0/minute`: a rate lets at least one request through; `throttle(none)` takes an operation out of throttling
//! ```
//!
//! `none` with a rate:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::api::{ApiError, Ctx};
//! #[zeste::endpoint(POST, path = "ping", rule(anyone), throttle(none, user = "5/minute"))]
//! pub async fn ping(_ctx: &Ctx) -> Result<i64, ApiError> {
//!     Ok(1)
//! }
//! // error: `throttle(none)` takes the operation out of throttling: it has no rate nor scope
//! ```
//!
//! An empty throttle:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::View;
//! #[derive(View)]
//! #[view(path = "dashboard", throttle())]
//! #[rule(anyone)]
//! pub struct Dashboard;
//! // error: an empty `throttle(..)`: give `anonymous = "…"`, `user = "…"`, `scope = "…"`, or `none`
//! ```
//!
//! `throttle` without its rates:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::View;
//! #[derive(View)]
//! #[view(path = "dashboard", throttle)]
//! #[rule(anyone)]
//! pub struct Dashboard;
//! // error: `throttle` says its rates: `throttle(anonymous = "100/hour", user = "1000/hour")`, `throttle(scope = "…", user = "…")`, or `throttle(none)`
//! ```
//!
//! A key throttling does not know (`users`):
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Station)]
//! # pub struct StationOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = Station, path = "stations", out = StationOut, throttle(users = "100/hour"))]
//! #[rule(anyone)]
//! pub struct StationResource;
//! // error: unknown key: expected `anonymous = "…"`, `user = "…"`, `scope = "…"` or `none`
//! ```
//!
//! A scope that is not a name:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Station)]
//! # pub struct StationOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = Station, path = "stations", out = StationOut, throttle(scope = "the reports"))]
//! #[rule(anyone)]
//! pub struct StationResource;
//! // error: a scope is a name of letters, digits, `_` and `-`: `scope = "uploads"`
//! ```
