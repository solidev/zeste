//! The compile errors of the pagination ([`crate::api::pagination`]), as
//! doctests: a baseline that compiles, then each mistake, which must not.
//! Hidden from the documentation; `tests/errors.rs` holds each to its
//! `// error:` comment.
//!
//! The baseline: a resource by a cursor, ordered by its columns and by a
//! column of the model its key points to; one by a cursor ordered by
//! choices, a PostgreSQL enum, a typed key, nullable or not; one by limit
//! and offset, its count estimated; one by pages, not counted, ordered by
//! an aggregate, another ordered by an array and JSON; one without
//! pagination, its rows capped (`max_rows`); the application's defaults.
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_city")]
//! pub struct City { pub id: i64, pub name: String }
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_bill")]
//! pub struct Bill {
//!     pub id: i64,
//!     pub date: jiff::civil::Date,
//!     pub paid: Option<jiff::civil::Date>,
//!     #[fk(City, reverse = bills)]
//!     pub city_id: i64,
//! }
//!
//! #[derive(Debug, Clone, Serializer)]
//! #[serializer(model = Bill)]
//! pub struct BillOut { pub id: Option<i64> }
//!
//! #[derive(Debug, Clone, Serializer)]
//! #[serializer(model = City)]
//! pub struct CityOut { pub id: Option<i64> }
//!
//! #[derive(Resource)]
//! #[resource(model = Bill, path = "bills", out = BillOut, pagination = cursor, page_size = 50)]
//! #[rule(anyone)]
//! #[ordering(by(id, date, paid, city = Bill::city().name()), default("-date"))]
//! pub struct BillResource;
//!
//! #[derive(Resource)]
//! #[resource(model = Bill, path = "rows", out = BillOut, pagination = limit_offset, count = estimate, walk = "300ms")]
//! #[rule(anyone)]
//! pub struct BillRows;
//!
//! #[derive(Resource)]
//! #[resource(model = City, path = "cities", out = CityOut, pagination = pages, count = none)]
//! #[rule(anyone)]
//! #[ordering(by(name, bills = City::bills().count()), default("-bills"))]
//! pub struct CityResource;
//!
//! #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, zeste::TextChoices)]
//! pub enum Size {
//!     #[default]
//!     #[choice("small")]
//!     Small,
//!     #[choice("large")]
//!     Large,
//! }
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_parcel")]
//! pub struct Parcel {
//!     pub id: ParcelId,
//!     #[column(max_length = 10)]
//!     pub size: Size,
//!     #[column(max_length = 10)]
//!     pub wrap: Option<Size>,
//!     #[column(sql = "mood")]
//!     pub mood: zeste::db::types::EnumValue,
//!     #[column(sql = "mood")]
//!     pub feel: Option<zeste::db::types::EnumValue>,
//!     pub tags: Vec<String>,
//!     pub data: Json,
//! }
//!
//! #[derive(Debug, Clone, Serializer)]
//! #[serializer(model = Parcel)]
//! pub struct ParcelOut { pub id: Option<ParcelId> }
//!
//! #[derive(Resource)]
//! #[resource(model = Parcel, path = "parcels", out = ParcelOut, pagination = cursor)]
//! #[rule(anyone)]
//! #[ordering(by(id, size, wrap, mood, feel), default("size"))]
//! pub struct ParcelResource;
//!
//! #[derive(Resource)]
//! #[resource(model = Parcel, path = "tagged", out = ParcelOut, pagination = pages)]
//! #[rule(anyone)]
//! #[ordering(by(tags, data))]
//! pub struct ParcelPages;
//!
//! #[derive(Resource)]
//! #[resource(model = City, path = "towns", out = CityOut, pagination = none, max_rows = 500)]
//! #[rule(anyone)]
//! #[ordering(by(name), default("name"))]
//! pub struct Towns;
//!
//! let _app = zeste::Application::new("Bills", "1")
//!     .pagination(zeste::api::Pagination::LimitOffset)
//!     .count(zeste::api::Count::Estimate);
//! ```
//!
//! A cursor resource ordered by an aggregate:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_city")]
//! # pub struct City { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_bill")]
//! # pub struct Bill { pub id: i64, #[fk(City, reverse = bills)] pub city_id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = City)]
//! # pub struct CityOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = City, path = "cities", out = CityOut, pagination = cursor)]
//! #[rule(anyone)]
//! #[ordering(by(name, bills = City::bills().count()), default("name"))]
//! pub struct CityResource;
//! // error: a cursor follows columns: this ordering name orders by a value computed (an aggregate, an annotation, an expression) or through a relation to many
//! ```
//!
//! A cursor resource ordered through a relation to many (a city's bills:
//! several rows each):
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_city")]
//! # pub struct City { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_bill")]
//! # pub struct Bill { pub id: i64, pub code: String, #[fk(City, reverse = bills)] pub city_id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = City)]
//! # pub struct CityOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = City, path = "cities", out = CityOut, pagination = cursor)]
//! #[rule(anyone)]
//! #[ordering(by(name, billed = City::bills().code()), default("name"))]
//! pub struct CityResource;
//! // error: a cursor follows columns: this ordering name orders by a value computed (an aggregate, an annotation, an expression) or through a relation to many
//! ```
//!
//! A cursor resource ordered by an array, a type a cursor has no kind
//! for (nor JSON, a geometry, a type of your own):
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_parcel")]
//! # pub struct Parcel { pub id: i64, pub tags: Vec<String> }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Parcel)]
//! # pub struct ParcelOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = Parcel, path = "parcels", out = ParcelOut, pagination = cursor)]
//! #[rule(anyone)]
//! #[ordering(by(id, tags), default("id"))]
//! pub struct ParcelResource;
//! // error: a cursor cannot hold this ordering name's value: its column is of a type a cursor has no kind for
//! ```
//!
//! The same through a nullable column of JSON:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_parcel")]
//! # pub struct Parcel { pub id: i64, pub data: Option<Json> }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Parcel)]
//! # pub struct ParcelOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = Parcel, path = "parcels", out = ParcelOut, pagination = cursor)]
//! #[rule(anyone)]
//! #[ordering(by(id, data), default("id"))]
//! pub struct ParcelResource;
//! // error: a cursor cannot hold this ordering name's value: its column is of a type a cursor has no kind for
//! ```
//!
//! A pagination zeste does not have:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_city")]
//! # pub struct City { pub id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = City)]
//! # pub struct CityOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = City, path = "cities", out = CityOut, pagination = keyset)]
//! #[rule(anyone)]
//! pub struct CityResource;
//! // error: unknown pagination `keyset`: expected `pages`, `limit_offset`, `cursor` or `none`
//! ```
//!
//! A count zeste does not have:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_city")]
//! # pub struct City { pub id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = City)]
//! # pub struct CityOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = City, path = "cities", out = CityOut, count = approximate)]
//! #[rule(anyone)]
//! pub struct CityResource;
//! // error: unknown count `approximate`: expected `exact`, `estimate` or `none`
//! ```
//!
//! A count for a cursor, which has none:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_city")]
//! # pub struct City { pub id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = City)]
//! # pub struct CityOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = City, path = "cities", out = CityOut, pagination = cursor, count = estimate)]
//! #[rule(anyone)]
//! pub struct CityResource;
//! // error: a cursor does not count its rows: `count` is for `pagination = pages` or `limit_offset`
//! ```
//!
//! A list without pagination that does not say how many rows at most:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_city")]
//! # pub struct City { pub id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = City)]
//! # pub struct CityOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = City, path = "cities", out = CityOut, pagination = none)]
//! #[rule(anyone)]
//! pub struct CityResource;
//! // error: `pagination = none` answers every row: say how many at most, `max_rows = 500`
//! ```
//!
//! `max_rows` on a list paginated:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_city")]
//! # pub struct City { pub id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = City)]
//! # pub struct CityOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = City, path = "cities", out = CityOut, pagination = pages, max_rows = 500)]
//! #[rule(anyone)]
//! pub struct CityResource;
//! // error: `max_rows` caps a list without pagination, and this one is paginated by `pages`: remove `max_rows`, or say `pagination = none`
//! ```
//!
//! A time a page's walk cannot last:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_city")]
//! # pub struct City { pub id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = City)]
//! # pub struct CityOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = City, path = "cities", out = CityOut, walk = "300")]
//! #[rule(anyone)]
//! pub struct CityResource;
//! // error: `walk = "300"` is not a time: write a number of milliseconds or of seconds (`"300ms"`, `"2s"`), more than 0
//! ```
//!
//! A walk for a list without pages:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_city")]
//! # pub struct City { pub id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = City)]
//! # pub struct CityOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = City, path = "cities", out = CityOut, pagination = none, max_rows = 500, walk = "300ms")]
//! #[rule(anyone)]
//! pub struct CityResource;
//! // error: `walk` is how long a page is looked for, and this list has no pages: remove `walk`, or give it a pagination
//! ```
//!
//! A count for a list without pagination, which counts none:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_city")]
//! # pub struct City { pub id: i64 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = City)]
//! # pub struct CityOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = City, path = "cities", out = CityOut, pagination = none, max_rows = 500, count = exact)]
//! #[rule(anyone)]
//! pub struct CityResource;
//! // error: a list without pagination answers every row and counts none: `count` is for `pagination = pages` or `limit_offset`
//! ```
