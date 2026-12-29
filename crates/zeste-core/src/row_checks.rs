//! The compile errors of `#[derive(Row)]`, a struct read as the rows of a
//! query of one model, as doctests: a baseline that compiles, then each
//! mistake. Hidden from the documentation; `tests/errors.rs` holds each to
//! its `// error:` comment.
//!
//! The models: a region, its stations (a reverse relation), and a
//! station's manager, a nullable key.
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region", prefix = "reg")]
//! # #[reverse(name = stations, model = Station, fk = "region_id")]
//! # pub struct Region { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_person")]
//! # pub struct Person { pub id: i64, pub name: String, pub phone: Option<String> }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station {
//! #     pub id: i64, pub name: String, pub floors: Option<i32>,
//! #     #[fk(Region)] pub region_id: i64,
//! #     #[fk(Person, on_delete = set_null)] pub manager_id: Option<i64>,
//! # }
//! #[derive(Debug, Row)]
//! #[row(of = Station)]
//! pub struct StationSheet {
//!     pub id: i64,
//!     pub name: String,
//!     /// May be null: an `Option`.
//!     pub floors: Option<i32>,
//!     #[row(from = region.name, name = "region")]
//!     pub region_name: String,
//!     #[row(from = manager.phone)]
//!     pub phone: Option<String>,
//!     #[row(expr = Station::name().upper())]
//!     pub shout: String,
//!     #[row(skip)]
//!     pub note: String,
//!     /// Rows nested: through a key not null, and a nullable one.
//!     #[row(nested = region)]
//!     pub place: RegionBrief,
//!     #[row(nested = manager)]
//!     pub manager: Option<PersonBrief>,
//! }
//!
//! #[derive(Debug, Row)]
//! #[row(of = Region)]
//! pub struct RegionBrief {
//!     pub id: i64,
//!     pub name: String,
//!     #[row(expr = |r| r.stations().rows().count())]
//!     pub stations: i64,
//! }
//!
//! #[derive(Debug, Row)]
//! #[row(of = Person)]
//! pub struct PersonBrief {
//!     pub name: String,
//!     pub phone: Option<String>,
//! }
//!
//! #[derive(Debug, Row)]
//! #[row(of = Region)]
//! pub struct RegionCount {
//!     pub name: String,
//!     #[row(expr = Region::stations().rows().count())]
//!     pub stations: i64,
//!     // The same, as a closure on the region's path.
//!     #[row(expr = |r| r.stations().rows().count())]
//!     pub again: i64,
//! }
//!
//! async fn read(db: &Db) -> Result<(), zeste::db::Error> {
//!     // Nothing written: the rows are the struct's.
//!     let query = Query::<Station>::new()
//!         .select(StationSheet::columns())
//!         .filter(Station::name().icontains("gare"))
//!         .order_by([Station::name().asc()]);
//!     let mut sheets = db.rows(&query).await?;
//!     for sheet in &mut sheets {
//!         sheet.note = format!("{} floors", sheet.floors.unwrap_or(0));
//!     }
//!     let _: Vec<StationSheet> = sheets;
//!
//!     // Read from its `Select` too, typed.
//!     let _: Vec<RegionCount> =
//!         db.rows(&Query::<Region>::new().select(RegionCount::columns()).into_select()).await?;
//!
//!     // Tuples as before.
//!     let _: Vec<(String,)> = db.rows(&Query::<Region>::new().select(Region::name())).await?;
//!     Ok(())
//! }
//! ```
//!
//! A count read as an `i32`:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, pub floors: Option<i32> }
//! #[derive(Debug, Row)]
//! #[row(of = Station)]
//! pub struct Counted {
//!     pub name: String,
//!     #[row(expr = func::count())]
//!     pub count: i32,
//! }
//! // error: a `i64` cannot be read as a `i32`
//! ```
//!
//! A nullable column read as a value:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, pub floors: Option<i32> }
//! #[derive(Debug, Row)]
//! #[row(of = Station)]
//! pub struct Sheet {
//!     pub name: String,
//!     pub floors: i32,
//! }
//! // error: a `std::option::Option<i32>` cannot be read as a `i32`
//! ```
//!
//! A path misspelt, in `from`: the compiler's words, at the attribute.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, #[fk(Region)] pub region_id: i64 }
//! #[derive(Debug, Row)]
//! #[row(of = Station)]
//! pub struct Sheet {
//!     #[row(from = region.nmae)]
//!     pub region: String,
//! }
//! // error: no method named `nmae` found
//! ```
//!
//! A path misspelt in a closure: the compiler's words, in the closure.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String }
//! #[derive(Debug, Row)]
//! #[row(of = Station)]
//! pub struct Sheet {
//!     #[row(expr = |s| s.nmae().upper())]
//!     pub shout: String,
//! }
//! // error: no method named `nmae` found
//! ```
//!
//! A field that is not a column of the model:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String }
//! #[derive(Debug, Row)]
//! #[row(of = Station)]
//! pub struct Sheet {
//!     pub nmae: String,
//! }
//! // error: no method named `nmae` found
//! ```
//!
//! A value of Rust where a column is expected:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String }
//! #[derive(Debug, Row)]
//! #[row(of = Station)]
//! pub struct Sheet {
//!     #[row(expr = 3)]
//!     pub three: i32,
//! }
//! // error: `{integer}` is not a column nor an expression of a known type
//! ```
//!
//! A row without its model:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Row)]
//! pub struct Sheet {
//!     pub name: String,
//! }
//! // error: a row says the model of the queries it reads: `#[row(of = Model)]`; a CTE's columns without a model: `#[row(cte)]`
//! ```
//!
//! Two sources for one field:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String }
//! #[derive(Debug, Row)]
//! #[row(of = Station)]
//! pub struct Sheet {
//!     #[row(from = name, expr = func::count())]
//!     pub name: String,
//! }
//! // error: a field reads one column: `from`, `expr` or `skip`, not two of them
//! ```
//!
//! An attribute it does not know:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String }
//! #[derive(Debug, Row)]
//! #[row(of = Station)]
//! pub struct Sheet {
//!     #[row(rename = "label")]
//!     pub name: String,
//! }
//! // error: expected `from = a.b`, `expr = …`, `nested = a.b`, `skip`, `hidden` or `name = "…"`
//! ```
//!
//! A field both hidden (read, not sent) and skipped (not read):
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String }
//! #[derive(Debug, Row)]
//! #[row(of = Station)]
//! pub struct Sheet {
//!     #[row(skip, hidden)]
//!     pub name: String,
//! }
//! // error: `hidden` is read and not sent, `skip` is not read: a field is one or the other
//! ```
//!
//! A hidden field named on the wire:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String }
//! #[derive(Debug, Row)]
//! #[row(of = Station)]
//! pub struct Sheet {
//!     #[row(hidden, name = "label")]
//!     pub name: String,
//! }
//! // error: a `hidden` field is not sent: it has no name on the wire
//! ```
//!
//! Two fields of the same name on the wire:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, pub code: String }
//! #[derive(Debug, Row)]
//! #[row(of = Station)]
//! pub struct Sheet {
//!     pub name: String,
//!     #[row(name = "name")]
//!     pub code: String,
//! }
//! // error: `name` is the name of two fields on the wire
//! ```
//!
//! A row selected on a query of another model:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String }
//! #[derive(Debug, Row)]
//! #[row(of = Station)]
//! pub struct Sheet {
//!     pub name: String,
//! }
//! let query = Query::<Region>::new().select(Sheet::columns());
//! // error: `main::Sheet` reads the rows of a query of another model, not of `Region`
//! ```
//!
//! A row read as another:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String }
//! #[derive(Debug, Row)]
//! #[row(of = Station)]
//! pub struct Sheet {
//!     pub name: String,
//! }
//! async fn read(db: &Db) -> Result<(), zeste::db::Error> {
//!     let query = Query::<Station>::new().select(Sheet::columns()).into_select();
//!     let rows: Vec<(String,)> = db.rows(&query).await?;
//!     Ok(())
//! }
//! // error: the rows of this query are `main::Sheet`, and cannot be read as `(std::string::String,)`
//! ```
//!
//! A row nested behind a nullable key, not an `Option`:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # #[reverse(name = stations, model = Station, fk = "region_id")]
//! # pub struct Region {
//! #     pub id: i64, pub name: String,
//! #     #[fk(Region, name = parent, on_delete = set_null)] pub parent_id: Option<i64>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, #[fk(Region)] pub region_id: i64 }
//! #[derive(Debug, Row)]
//! #[row(of = Region)]
//! pub struct RegionBrief {
//!     pub id: i64,
//!     pub name: String,
//! }
//! #[derive(Debug, Row)]
//! #[row(of = Station)]
//! pub struct Sheet {
//!     pub name: String,
//!     #[row(nested = region.parent)]
//!     pub parent: RegionBrief,
//! }
//! // error: a nested row behind a nullable key is an `Option`
//! ```
//!
//! A row nested through a relation to many:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # #[reverse(name = stations, model = Station, fk = "region_id")]
//! # pub struct Region {
//! #     pub id: i64, pub name: String,
//! #     #[fk(Region, name = parent, on_delete = set_null)] pub parent_id: Option<i64>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, #[fk(Region)] pub region_id: i64 }
//! #[derive(Debug, Row)]
//! #[row(of = Station)]
//! pub struct StationBrief {
//!     pub name: String,
//! }
//! #[derive(Debug, Row)]
//! #[row(of = Region)]
//! pub struct Sheet {
//!     pub name: String,
//!     #[row(nested = stations)]
//!     pub stations: Option<StationBrief>,
//! }
//! // error: a nested row is read through relations to one: this path crossed a relation to many
//! ```
//!
//! A row of another model:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # #[reverse(name = stations, model = Station, fk = "region_id")]
//! # pub struct Region {
//! #     pub id: i64, pub name: String,
//! #     #[fk(Region, name = parent, on_delete = set_null)] pub parent_id: Option<i64>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, #[fk(Region)] pub region_id: i64 }
//! #[derive(Debug, Row)]
//! #[row(of = Station)]
//! pub struct StationBrief {
//!     pub name: String,
//! }
//! #[derive(Debug, Row)]
//! #[row(of = Station)]
//! pub struct Sheet {
//!     pub name: String,
//!     #[row(nested = region)]
//!     pub region: StationBrief,
//! }
//! // error: `StationBrief` is not a row of `Region`, the model this path leads to
//! ```
//!
//! A row whose `expr` is written from its model's root, nested:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # #[reverse(name = stations, model = Station, fk = "region_id")]
//! # pub struct Region {
//! #     pub id: i64, pub name: String,
//! #     #[fk(Region, name = parent, on_delete = set_null)] pub parent_id: Option<i64>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, #[fk(Region)] pub region_id: i64 }
//! #[derive(Debug, Row)]
//! #[row(of = Region)]
//! pub struct RegionCount {
//!     pub name: String,
//!     #[row(expr = Region::stations().rows().count())]
//!     pub stations: i64,
//! }
//! #[derive(Debug, Row)]
//! #[row(of = Station)]
//! pub struct Sheet {
//!     pub name: String,
//!     #[row(nested = region)]
//!     pub region: RegionCount,
//! }
//! // error: `RegionCount` cannot be nested: its field `stations` is written from `Region`'s root (`expr = Region::…`)
//! ```
//!
//! `nested` naming a column:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # #[reverse(name = stations, model = Station, fk = "region_id")]
//! # pub struct Region {
//! #     pub id: i64, pub name: String,
//! #     #[fk(Region, name = parent, on_delete = set_null)] pub parent_id: Option<i64>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, #[fk(Region)] pub region_id: i64 }
//! #[derive(Debug, Row)]
//! #[row(of = Region)]
//! pub struct RegionBrief {
//!     pub name: String,
//! }
//! #[derive(Debug, Row)]
//! #[row(of = Station)]
//! pub struct Sheet {
//!     #[row(nested = region_id)]
//!     pub region: RegionBrief,
//! }
//! // error: `zeste::prelude::Path<i64>` is not a path to a model
//! ```
//!
//! A nested field of a type that is no row:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # #[reverse(name = stations, model = Station, fk = "region_id")]
//! # pub struct Region {
//! #     pub id: i64, pub name: String,
//! #     #[fk(Region, name = parent, on_delete = set_null)] pub parent_id: Option<i64>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, #[fk(Region)] pub region_id: i64 }
//! #[derive(Debug, Row)]
//! #[row(of = Station)]
//! pub struct Sheet {
//!     pub name: String,
//!     #[row(nested = region)]
//!     pub region: String,
//! }
//! // error: `std::string::String` is not a row that can be nested
//! // error: `std::string::String` is not a row of `Region`, the model this path leads to
//! ```
//!
//! A row that nests another, as a CTE's columns:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # #[reverse(name = stations, model = Station, fk = "region_id")]
//! # pub struct Region {
//! #     pub id: i64, pub name: String,
//! #     #[fk(Region, name = parent, on_delete = set_null)] pub parent_id: Option<i64>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, #[fk(Region)] pub region_id: i64 }
//! #[derive(Debug, Row)]
//! #[row(of = Region)]
//! pub struct RegionBrief {
//!     pub id: i64,
//!     pub name: String,
//! }
//! #[derive(Debug, Row)]
//! #[row(of = Station)]
//! pub struct Sheet {
//!     pub name: String,
//!     #[row(nested = region)]
//!     pub region: RegionBrief,
//! }
//! let cte = zeste::query::Cte::of("sheets", Query::<Station>::new().select(Sheet::columns()));
//! // error: `main::Sheet` does not name a CTE's columns
//! ```
//!
//! `nested` on a row without a model:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # #[reverse(name = stations, model = Station, fk = "region_id")]
//! # pub struct Region {
//! #     pub id: i64, pub name: String,
//! #     #[fk(Region, name = parent, on_delete = set_null)] pub parent_id: Option<i64>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, #[fk(Region)] pub region_id: i64 }
//! #[derive(Debug, Row)]
//! #[row(cte)]
//! pub struct Below {
//!     pub id: i64,
//!     #[row(nested = region)]
//!     pub region: i64,
//! }
//! // error: a row without a model nests no row: a nested row is read through its model's relations (`#[row(of = Model)]`)
//! ```
