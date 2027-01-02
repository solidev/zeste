//! The compile errors of the `Model` derive's checks, and of a
//! resource's default ordering, as doctests: a baseline that compiles,
//! then each mistake, which must not. Hidden from the documentation;
//! `cargo test --doc -p zeste` runs them.
//!
//! The baseline: a tree, a nullable key set to null, a text key given by
//! the application, a default ordering by a name of `by(..)`.
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_region", tree = "parent_id")]
//! pub struct Region {
//!     pub id: i64,
//!     #[fk(Region, on_delete = set_null)]
//!     pub parent_id: Option<i64>,
//! }
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_country", pk = "code", manual_key)]
//! pub struct Country {
//!     #[column(max_length = 2)]
//!     pub code: String,
//!     // A Rust value for the inputs, and the database's own default.
//!     #[column(max_length = 50, default = String::from("?"), db_default = "'?'")]
//!     pub name: String,
//! }
//!
//! #[derive(Debug, Clone, Serializer)]
//! #[serializer(model = Region)]
//! pub struct RegionOut { pub id: Option<i64> }
//!
//! #[derive(Resource)]
//! #[resource(model = Region, path = "regions", out = RegionOut)]
//! #[ordering(by(id), default("-id"))]
//! #[rule(anyone)]
//! pub struct RegionResource;
//! ```
//!
//! `set_null` on a key that cannot be null:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_region")]
//! pub struct Region {
//!     pub id: i64,
//!     #[fk(Region, on_delete = set_null)]
//!     pub parent_id: i64,
//! }
//! // error: `on_delete = set_null` needs a nullable key: make the field an `Option`
//! ```
//!
//! A text key the database would have to generate:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_country", pk = "code")]
//! pub struct Country {
//!     pub code: String,
//! }
//! // error: zeste makes only integer and uuid keys, and `code` is `text`: give it yourself, #[model(manual_key)]
//! ```
//!
//! The primary key said on its column:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_company")]
//! pub struct Company {
//!     #[column(primary_key)]
//!     pub siren: String,
//! }
//! // error: the primary key is said on the model, not on its column: `#[model(pk = "siren")]`, and `manual_key` when the application gives its values
//! ```
//!
//! A tree whose parent is not a field:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_region", tree = "parent")]
//! pub struct Region {
//!     pub id: i64,
//!     #[fk(Region)]
//!     pub parent_id: Option<i64>,
//! }
//! // error: the model has no `parent` field for its tree's parent
//! ```
//!
//! A default ordering by a name that is not an ordering's:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Region)]
//! # pub struct RegionOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = Region, path = "regions", out = RegionOut)]
//! #[ordering(by(id, name), default("nmae"))]
//! #[rule(anyone)]
//! pub struct RegionResource;
//! // error: `nmae` is not an ordering name: the default orders by names of `by(..)` or `hidden(..)` (id, name)
//! ```
//!
//! An action's parameters: the baseline.
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::api::{ApiError, Ctx};
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region { pub id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Region)]
//! # pub struct RegionOut { pub id: Option<i64> }
//! # #[derive(Resource)]
//! # #[resource(model = Region, path = "regions", out = RegionOut, actions)]
//! # #[rule(anyone)]
//! # pub struct RegionResource;
//! #[zeste::actions]
//! impl RegionResource {
//!     #[action(POST)]
//!     pub async fn rename(_ctx: &Ctx, region: Region, #[query] to: String) -> Result<i64, ApiError> {
//!         Ok(region.id)
//!     }
//! }
//! ```
//!
//! A `#[query]` parameter under a name zeste reads itself:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::api::{ApiError, Ctx};
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region { pub id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Region)]
//! # pub struct RegionOut { pub id: Option<i64> }
//! # #[derive(Resource)]
//! # #[resource(model = Region, path = "regions", out = RegionOut, actions)]
//! # #[rule(anyone)]
//! # pub struct RegionResource;
//! #[zeste::actions]
//! impl RegionResource {
//!     #[action(GET)]
//!     pub async fn top(#[query] page: i64) -> Result<i64, ApiError> {
//!         Ok(page)
//!     }
//! }
//! // error: the action `top` reads the `#[query]` parameter `page` twice, or under a name zeste reads itself (page, page_size, limit, offset, cursor, ordering, search, fields, omit, include, format, export, no_cache, nocache, and lang with the feature `i18n`): give it another with `#[query(name = "…")]`
//! ```
//!
//! The query string under another name than `params`:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::api::{ApiError, Ctx};
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region { pub id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Region)]
//! # pub struct RegionOut { pub id: Option<i64> }
//! # #[derive(Resource)]
//! # #[resource(model = Region, path = "regions", out = RegionOut, actions)]
//! # #[rule(anyone)]
//! # pub struct RegionResource;
//! #[zeste::actions]
//! impl RegionResource {
//!     #[action(GET)]
//!     pub async fn top(query: &zeste::api::QueryParams) -> Result<i64, ApiError> {
//!         Ok(0)
//!     }
//! }
//! // error: the query string is the parameter named `params`: name it so (or `_params`)
//! ```
//!
//! A misspelt `mode`: the object, of the wrong type, on the parameter:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::api::{ApiError, Ctx};
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region { pub id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Region)]
//! # pub struct RegionOut { pub id: Option<i64> }
//! # #[derive(Resource)]
//! # #[resource(model = Region, path = "regions", out = RegionOut, actions)]
//! # #[rule(anyone)]
//! # pub struct RegionResource;
//! #[zeste::actions]
//! impl RegionResource {
//!     #[action(POST)]
//!     pub async fn rename(mod_: ()) -> Result<i64, ApiError> {
//!         Ok(0)
//!     }
//! }
//! // error: `()` is not this action's object
//! ```
//!
//! A mode that hides a field the output does not have:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Region)]
//! # pub struct RegionOut { pub id: Option<i64>, pub name: Option<String> }
//! #[derive(Debug, Clone, Copy, PartialEq, Eq)]
//! pub enum Mode { All, Some }
//!
//! #[derive(Resource)]
//! #[resource(model = Region, path = "regions", out = RegionOut, mode = Mode)]
//! #[rule(staff, mode = Mode::All)]
//! #[rule(anyone, mode = Mode::Some)]
//! #[mode(Mode::All, query = Query::new())]
//! #[mode(Mode::Some, query = Query::new(), hide(nmae))]
//! pub struct RegionResource;
//! // error: `hide(nmae)`: `nmae` is not a field of the resource's output
//! ```
//!
//! A nested field's `fields(..)` and `allow(..)` name fields of the child
//! serializer, as they go out (`parent`, not `parent_id`).
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::Serializer;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region { pub id: i64, pub name: String, #[fk(Region)] pub parent_id: Option<i64> }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, #[fk(Region)] pub region_id: i64 }
//! #[derive(Debug, Clone, Serializer)]
//! #[serializer(model = Region)]
//! pub struct RegionOut {
//!     pub id: Option<i64>,
//!     pub name: Option<String>,
//!     #[field(name = "parent")]
//!     pub parent_id: Option<Option<i64>>,
//! }
//!
//! #[derive(Debug, Clone, Serializer)]
//! #[serializer(model = Station)]
//! pub struct StationOut {
//!     pub id: Option<i64>,
//!     #[nested(key = region_id, fields(id, name), allow(parent), on_request)]
//!     pub region_details: Option<RegionOut>,
//! }
//! ```
//!
//! A name of `fields(..)` the child does not have:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::Serializer;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region { pub id: i64, pub name: String, #[fk(Region)] pub parent_id: Option<i64> }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, #[fk(Region)] pub region_id: i64 }
//! #[derive(Debug, Clone, Serializer)]
//! #[serializer(model = Region)]
//! pub struct RegionOut {
//!     pub id: Option<i64>,
//!     pub name: Option<String>,
//!     #[field(name = "parent")]
//!     pub parent_id: Option<Option<i64>>,
//! }
//!
//! #[derive(Debug, Clone, Serializer)]
//! #[serializer(model = Station)]
//! pub struct StationOut {
//!     pub id: Option<i64>,
//!     #[nested(key = region_id, fields(id, nmae), allow(parent), on_request)]
//!     pub region_details: Option<RegionOut>,
//! }
//! // error: `fields(..)` of `region_details` names `nmae`: RegionOut has no such field
//! ```
//!
//! A name of `allow(..)` the child does not have:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::Serializer;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region { pub id: i64, pub name: String, #[fk(Region)] pub parent_id: Option<i64> }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, #[fk(Region)] pub region_id: i64 }
//! #[derive(Debug, Clone, Serializer)]
//! #[serializer(model = Region)]
//! pub struct RegionOut {
//!     pub id: Option<i64>,
//!     pub name: Option<String>,
//!     #[field(name = "parent")]
//!     pub parent_id: Option<Option<i64>>,
//! }
//!
//! #[derive(Debug, Clone, Serializer)]
//! #[serializer(model = Station)]
//! pub struct StationOut {
//!     pub id: Option<i64>,
//!     #[nested(key = region_id, fields(id, name), allow(parnet), on_request)]
//!     pub region_details: Option<RegionOut>,
//! }
//! // error: `allow(..)` of `region_details` names `parnet`: RegionOut has no such field
//! ```
//!
//! A mode's `hide(..)` path is followed through the nested fields: each
//! name before a `.` is a nested field, the last one a field of its child.
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, #[fk(Region)] pub region_id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Region)]
//! # pub struct RegionOut { pub id: Option<i64>, pub name: Option<String> }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Station)]
//! # pub struct StationOut {
//! #     pub id: Option<i64>,
//! #     pub name: Option<String>,
//! #     #[nested(key = region_id)]
//! #     pub region_details: Option<RegionOut>,
//! # }
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq)]
//! # pub enum Mode { All, Some }
//! #[derive(Resource)]
//! #[resource(model = Station, path = "stations", out = StationOut, mode = Mode)]
//! #[rule(staff, mode = Mode::All)]
//! #[rule(anyone, mode = Mode::Some)]
//! #[mode(Mode::All, query = Query::new())]
//! #[mode(Mode::Some, query = Query::new(), hide(name, region_details.name))]
//! pub struct StationResource;
//! ```
//!
//! The last name is not a field of the nested one:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, #[fk(Region)] pub region_id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Region)]
//! # pub struct RegionOut { pub id: Option<i64>, pub name: Option<String> }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Station)]
//! # pub struct StationOut {
//! #     pub id: Option<i64>,
//! #     pub name: Option<String>,
//! #     #[nested(key = region_id)]
//! #     pub region_details: Option<RegionOut>,
//! # }
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq)]
//! # pub enum Mode { All, Some }
//! #[derive(Resource)]
//! #[resource(model = Station, path = "stations", out = StationOut, mode = Mode)]
//! #[rule(staff, mode = Mode::All)]
//! #[rule(anyone, mode = Mode::Some)]
//! #[mode(Mode::All, query = Query::new())]
//! #[mode(Mode::Some, query = Query::new(), hide(region_details.nmae))]
//! pub struct StationResource;
//! // error: `hide(region_details.nmae)`: `nmae` is not a field of `region_details`
//! ```
//!
//! A name before a `.` is a field, but not a nested one:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, #[fk(Region)] pub region_id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Region)]
//! # pub struct RegionOut { pub id: Option<i64>, pub name: Option<String> }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Station)]
//! # pub struct StationOut {
//! #     pub id: Option<i64>,
//! #     pub name: Option<String>,
//! #     #[nested(key = region_id)]
//! #     pub region_details: Option<RegionOut>,
//! # }
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq)]
//! # pub enum Mode { All, Some }
//! #[derive(Resource)]
//! #[resource(model = Station, path = "stations", out = StationOut, mode = Mode)]
//! #[rule(staff, mode = Mode::All)]
//! #[rule(anyone, mode = Mode::Some)]
//! #[mode(Mode::All, query = Query::new())]
//! #[mode(Mode::Some, query = Query::new(), hide(name.id))]
//! pub struct StationResource;
//! // error: `StationOut` has no nested field of that name
//! ```
//!
//! A name before a `.` is not a field:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, #[fk(Region)] pub region_id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Region)]
//! # pub struct RegionOut { pub id: Option<i64>, pub name: Option<String> }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Station)]
//! # pub struct StationOut {
//! #     pub id: Option<i64>,
//! #     pub name: Option<String>,
//! #     #[nested(key = region_id)]
//! #     pub region_details: Option<RegionOut>,
//! # }
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq)]
//! # pub enum Mode { All, Some }
//! #[derive(Resource)]
//! #[resource(model = Station, path = "stations", out = StationOut, mode = Mode)]
//! #[rule(staff, mode = Mode::All)]
//! #[rule(anyone, mode = Mode::Some)]
//! #[mode(Mode::All, query = Query::new())]
//! #[mode(Mode::Some, query = Query::new(), hide(region_detials.name))]
//! pub struct StationResource;
//! // error: `hide(region_detials.name)`: `region_detials` is not a field of the resource's output
//! // And, since it is not a field, it is not a nested one either:
//! // error: `StationOut` has no nested field of that name
//! ```
//!
//! `action_is!` asks which action a request runs, by names the resource
//! has.
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Region)]
//! # pub struct RegionOut { pub id: Option<i64>, pub name: Option<String> }
//! #[derive(Resource)]
//! #[resource(model = Region, path = "regions", out = RegionOut)]
//! #[rule(anyone)]
//! pub struct RegionResource;
//!
//! fn listing(ctx: &zeste::api::Ctx) -> bool {
//!     zeste::action_is!(ctx, RegionResource, "list" | "retrieve")
//! }
//! ```
//!
//! A name that is no action of the resource:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Region)]
//! # pub struct RegionOut { pub id: Option<i64>, pub name: Option<String> }
//! #[derive(Resource)]
//! #[resource(model = Region, path = "regions", out = RegionOut)]
//! #[rule(anyone)]
//! pub struct RegionResource;
//!
//! fn listing(ctx: &zeste::api::Ctx) -> bool {
//!     zeste::action_is!(ctx, RegionResource, "lsit")
//! }
//! // error: `lsit` is not an action of `RegionResource` (its operations, its `#[actions]`, its behaviours' actions)
//! ```
//!
//! An annotated field reads what its expression gives: a count is a
//! `bigint`, a column has its own type, and a second `Option` sends a null
//! as one. `with = …` converts what is read.
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::Serializer;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # #[reverse(name = stations, model = Station, fk = "region_id")]
//! # pub struct Region { pub id: i64, pub name: String, pub rank: i32 }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, #[fk(Region)] pub region_id: i64 }
//! #[derive(Debug, Clone, Serializer)]
//! #[serializer(model = Region)]
//! pub struct RegionOut {
//!     pub id: Option<i64>,
//!     #[annotated(expr = Region::stations().count(), on_request)]
//!     pub stations_count: Option<i64>,
//!     #[annotated(expr = Region::rank() + 1, on_request)]
//!     pub next_rank: Option<i32>,
//!     #[annotated(expr = Region::name(), on_request)]
//!     pub label: Option<Option<String>>,
//!     #[annotated(expr = Region::rank(), with = wide, on_request)]
//!     pub wide_rank: Option<i64>,
//! }
//!
//! fn wide(rank: i32) -> i64 {
//!     i64::from(rank)
//! }
//! ```
//!
//! A count read as an `i32`: it compiled, and answered a 500.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::Serializer;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # #[reverse(name = stations, model = Station, fk = "region_id")]
//! # pub struct Region { pub id: i64, pub name: String, pub rank: i32 }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, #[fk(Region)] pub region_id: i64 }
//! #[derive(Debug, Clone, Serializer)]
//! #[serializer(model = Region)]
//! pub struct RegionOut {
//!     pub id: Option<i64>,
//!     #[annotated(expr = Region::stations().count(), on_request)]
//!     pub stations_count: Option<i32>,
//! }
//! // error: an annotated field cannot read a `i64` as a `i32`
//! ```
//!
//! A text read as a number:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::Serializer;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # #[reverse(name = stations, model = Station, fk = "region_id")]
//! # pub struct Region { pub id: i64, pub name: String, pub rank: i32 }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, #[fk(Region)] pub region_id: i64 }
//! #[derive(Debug, Clone, Serializer)]
//! #[serializer(model = Region)]
//! pub struct RegionOut {
//!     pub id: Option<i64>,
//!     #[annotated(expr = Region::name(), on_request)]
//!     pub label: Option<i64>,
//! }
//! // error: an annotated field cannot read a `std::string::String` as a `i64`
//! ```
//!
//! A function that takes another type than the expression gives:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::Serializer;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # #[reverse(name = stations, model = Station, fk = "region_id")]
//! # pub struct Region { pub id: i64, pub name: String, pub rank: i32 }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, #[fk(Region)] pub region_id: i64 }
//! #[derive(Debug, Clone, Serializer)]
//! #[serializer(model = Region)]
//! pub struct RegionOut {
//!     pub id: Option<i64>,
//!     #[annotated(expr = Region::name(), with = wide, on_request)]
//!     pub label: Option<i64>,
//! }
//!
//! fn wide(rank: i32) -> i64 {
//!     i64::from(rank)
//! }
//! // error: an annotated field cannot read a `std::string::String` as a `i32`
//! ```
//!
//! One spelling: `group("…", …)` on a field as in a rule, `name = "…"` for
//! a filter as everywhere else.
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::{FilterSet, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region { pub id: i64, pub kind: String }
//! #[derive(Debug, Clone, Serializer)]
//! #[serializer(model = Region)]
//! pub struct RegionOut {
//!     #[field(readable(group("drivers_*", "managers")))]
//!     pub id: Option<i64>,
//! }
//!
//! #[derive(Debug, Default, FilterSet)]
//! #[filterset(model = Region)]
//! pub struct RegionFilters {
//!     #[filter(path = Region::kind(), name = "type")]
//!     pub kind: Option<String>,
//! }
//! ```
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{FilterSet, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region { pub id: i64, pub kind: String }
//! #[derive(Debug, Clone, Serializer)]
//! #[serializer(model = Region)]
//! pub struct RegionOut {
//!     #[field(readable(group = "drivers_*"))] // now group("drivers_*")
//!     pub id: Option<i64>,
//! }
//! // error: `group = "…"` is now `group("…", …)`, as in a rule
//! ```
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{FilterSet, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region { pub id: i64, pub kind: String }
//! #[derive(Debug, Default, FilterSet)]
//! #[filterset(model = Region)]
//! pub struct RegionFilters {
//!     #[filter(path = Region::kind(), param = "type")] // now name = "type"
//!     pub kind: Option<String>,
//! }
//! // error: `param = "…"` is now `name = "…"`, as everywhere else
//! ```
//!
//! A nested field's ordering and search, written as a resource's:
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::Serializer;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_train")]
//! # pub struct Train { pub id: i64 }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_wagon")]
//! # pub struct Wagon { pub id: i64, #[fk(Train)] pub train_id: i64, pub position: i32, pub kind: String }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Wagon)]
//! # pub struct WagonOut { pub id: Option<i64> }
//! #[derive(Debug, Clone, Serializer)]
//! #[serializer(model = Train)]
//! pub struct TrainOut {
//!     #[nested(many, by = Wagon::train_id(), ordering(by(position), default("-position")),
//!              search(Wagon::kind()), search(Wagon::kind(), exact), on_request)]
//!     pub wagons_details: Option<Vec<WagonOut>>,
//! }
//! ```
//!
//! and checked as a resource's: a default that is not one of `by(..)`.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::Serializer;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_train")]
//! # pub struct Train { pub id: i64 }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_wagon")]
//! # pub struct Wagon { pub id: i64, #[fk(Train)] pub train_id: i64, pub position: i32, pub kind: String }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Wagon)]
//! # pub struct WagonOut { pub id: Option<i64> }
//! #[derive(Debug, Clone, Serializer)]
//! #[serializer(model = Train)]
//! pub struct TrainOut {
//!     #[nested(many, by = Wagon::train_id(), ordering(by(position), default("postion")), on_request)]
//!     pub wagons_details: Option<Vec<WagonOut>>,
//! }
//! // error: `postion` is not an ordering name: the default orders by names of `by(..)` or `hidden(..)` (position)
//! ```
//!
//! A many-to-many relation is typed by its two ends: what is loaded
//! through it is its target.
//!
//! ```
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_group")]
//! # pub struct Group { pub id: i64 }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_user")]
//! # #[m2m(name = groups, model = Group, through = "t_user_groups", from = "user_id", to = "group_id")]
//! # pub struct User { pub id: i64 }
//! async fn groups(db: &Db) -> Result<(), zeste::db::Error> {
//!     let of_each = db.load_m2m(Query::<Group>::new(), &USER_GROUPS, [1, 2]).await?;
//!     db.link(&USER_GROUPS, 1, 7).await?;
//!     Ok(())
//! }
//! ```
//!
//! Loaded as another model:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_group")]
//! # pub struct Group { pub id: i64 }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_user")]
//! # #[m2m(name = groups, model = Group, through = "t_user_groups", from = "user_id", to = "group_id")]
//! # pub struct User { pub id: i64 }
//! async fn groups(db: &Db) -> Result<(), zeste::db::Error> {
//!     let of_each = db.load_m2m(Query::<User>::new(), &USER_GROUPS, [1, 2]).await?;
//!     Ok(())
//! }
//! // The compiler's own words: a `Link<User, Group>` where a `Link<_, User>` is expected.
//! // error: mismatched types
//! ```
//!
//! A relation that is not many-to-many, linked:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_group")]
//! # pub struct Group { pub id: i64 }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_user")]
//! # pub struct User { pub id: i64, #[fk(Group, on_delete = cascade)] pub group_id: i64 }
//! async fn groups(db: &Db) -> Result<(), zeste::db::Error> {
//!     db.link(&USER_GROUP, 1, 7).await?;
//!     Ok(())
//! }
//! // The compiler's own words: a `Hop` where a `Link` is expected.
//! // error: mismatched types
//! ```
//!
//! A Rust `default` given SQL, as `default` was before `db_default`:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_station")]
//! pub struct Station {
//!     pub id: i64,
//!     #[column(max_length = 10, default = "'open'")]
//!     pub status: String,
//! }
//! // error: `default` is a Rust value; `"'open'"` is SQL: write `db_default = "'open'"`
//! ```
//!
//! A Rust `default` of another type than its column's:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_station")]
//! pub struct Station {
//!     pub id: i64,
//!     #[column(default = 4)]
//!     pub status: String,
//! }
//! // error: mismatched types
//! ```
//!
//! A binary column spelt `Vec<u8>`, even with its SQL type: it is
//! `Bytes`, whose type says `bytea` and base64 in JSON.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_ticket")]
//! pub struct Ticket {
//!     pub id: i64,
//!     #[column(sql = "bytea")]
//!     pub hash: Vec<u8>,
//! }
//! // error: a binary column is `Bytes` (zeste::db::types::Bytes), not `Vec<u8>`, which is an array of numbers
//! ```
//!
//! `spatial_index` on a column that is not geographic (a GiST index is
//! made by default on a `geography` or `geometry` column only):
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_station")]
//! pub struct Station {
//!     pub id: i64,
//!     #[column(max_length = 10, spatial_index = false)]
//!     pub code: String,
//! }
//! // error: `spatial_index` is for a geographic column (`sql = "geography(…)"` or `geometry(…)`): `code` is `character varying(10)`
//! ```
//!
//! A model of another crate's table (`elsewhere`), listed in `schema()`:
//! its migrations would create the table twice.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! use zeste::schema::Table;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_article", elsewhere)]
//! pub struct ArticleKey {
//!     pub id: ArticleKeyId,
//! }
//! pub fn schema() -> Vec<Table> {
//!     vec![Table::of::<ArticleKey>()]
//! }
//! // error: the table of `ArticleKey` is another crate's (`elsewhere`): it is not in this crate's `schema()`
//! ```
//!
//! And a crate's own model, given as another's:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_article")]
//! pub struct Article {
//!     pub id: ArticleId,
//! }
//! pub fn migrations() -> zeste::migrations::Domain {
//!     zeste::migrations::Domain::new("t", "migrations", vec![]).elsewhere::<Article>()
//! }
//! // error: `Article` does not say that its table is another crate's
//! ```
