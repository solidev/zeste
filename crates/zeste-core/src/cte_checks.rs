//! The compile errors of a CTE whose columns are a `#[derive(Row)]`
//! struct's (`Cte::of`, `Cte::recursive_of`, `#[row(cte)]`), as
//! doctests: a baseline that compiles, then each mistake. Hidden from the
//! documentation; `tests/errors.rs` holds each to its `// error:` comment.
//!
//! The models: regions in a tree (a nullable `parent_id`), and their
//! stations.
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region {
//! #     pub id: i64, pub name: String,
//! #     #[fk(Region, name = parent, on_delete = set_null)] pub parent_id: Option<i64>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station {
//! #     pub id: i64, pub name: String, pub floors: Option<i32>,
//! #     #[fk(Region)] pub region_id: i64,
//! # }
//! /// The regions that have stations, with their stations' floors.
//! #[derive(Debug, Row)]
//! #[row(of = Station)]
//! pub struct Busy {
//!     #[row(from = region_id)]
//!     pub region: i64,
//!     pub floors: Option<i32>,
//! }
//!
//! /// The regions below one, with their depth: a row without a model.
//! #[derive(Debug, Row)]
//! #[row(cte)]
//! pub struct Below {
//!     pub id: i64,
//!     pub depth: i64,
//! }
//!
//! async fn read(db: &Db) -> Result<(), zeste::db::Error> {
//!     let busy = Cte::of("busy", Query::<Station>::new().select(Busy::columns()));
//!     let query = Query::<Region>::new()
//!         .with(&busy)
//!         .join_cte(&busy.r(), Region::id().eq(busy.c().region()))
//!         .select((Region::name(), busy.c().floors()));
//!     let _: Vec<(String, Option<i32>)> = db.rows(&query).await?;
//!     let _ = Query::<Region>::new()
//!         .with(&busy)
//!         .filter(Region::id().in_sub(busy.values(|c| c.region())));
//!
//!     let below = Cte::recursive_of(
//!         "below",
//!         Query::<Region>::new()
//!             .filter(Region::id().eq(1))
//!             .select(Below::columns((Region::id(), func::int(0)))),
//!         |below| {
//!             Query::<Region>::new()
//!                 .join_cte(below, Region::parent_id().eq(below.c().id()))
//!                 .select(Below::columns((Region::id(), below.c().depth() + 1)))
//!         },
//!     );
//!     let rows = db.rows(&below.rows()).await?;
//!     let _: Vec<Below> = rows;
//!
//!     // Text, unchecked: a CTE built with `Cte::new` only.
//!     let named = Cte::new("named", &["id"], Query::<Region>::new().select(Region::id()));
//!     let _ = named.col::<i64>("id");
//!     let _ = named.r().alias("n").select("id");
//!     Ok(())
//! }
//! ```
//!
//! A CTE's column misspelt: the compiler's words.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region {
//! #     pub id: i64, pub name: String,
//! #     #[fk(Region, name = parent, on_delete = set_null)] pub parent_id: Option<i64>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station {
//! #     pub id: i64, pub name: String, pub floors: Option<i32>,
//! #     #[fk(Region)] pub region_id: i64,
//! # }
//! # #[derive(Debug, Row)]
//! # #[row(of = Station)]
//! # pub struct Busy { #[row(from = region_id)] pub region: i64, pub floors: Option<i32> }
//! fn f(busy: &Cte<Busy>) {
//!     let _ = busy.c().regoin();
//! }
//! // error: no method named `regoin` found for struct `BusyColumns`
//! ```
//!
//! A CTE of a row read by text: its columns are typed, `col` and `select`
//! are for `Cte::new`'s, and refused on a typed CTE, its `r()` and aliases.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region {
//! #     pub id: i64, pub name: String,
//! #     #[fk(Region, name = parent, on_delete = set_null)] pub parent_id: Option<i64>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station {
//! #     pub id: i64, pub name: String, pub floors: Option<i32>,
//! #     #[fk(Region)] pub region_id: i64,
//! # }
//! # #[derive(Debug, Row)]
//! # #[row(of = Station)]
//! # pub struct Busy { #[row(from = region_id)] pub region: i64, pub floors: Option<i32> }
//! fn f(busy: &Cte<Busy>) {
//!     let _ = busy.col::<i64>("region");
//!     let _ = busy.r().alias("b").select("region");
//! }
//! // error: the columns of a `Cte<Busy>` are typed: read them with `c()`, not named by text
//! ```
//!
//! A CTE's column compared with a column of another type:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region {
//! #     pub id: i64, pub name: String,
//! #     #[fk(Region, name = parent, on_delete = set_null)] pub parent_id: Option<i64>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station {
//! #     pub id: i64, pub name: String, pub floors: Option<i32>,
//! #     #[fk(Region)] pub region_id: i64,
//! # }
//! # #[derive(Debug, Row)]
//! # #[row(of = Station)]
//! # pub struct Busy { #[row(from = region_id)] pub region: i64, pub floors: Option<i32> }
//! fn f(busy: &Cte<Busy>) -> Cond {
//!     Region::name().eq(busy.c().region())
//! }
//! // error: a `std::string::String` column cannot be compared with `zeste::prelude::Typed<i64>`
//! ```
//!
//! A CTE's column that may be null, read as a value:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region {
//! #     pub id: i64, pub name: String,
//! #     #[fk(Region, name = parent, on_delete = set_null)] pub parent_id: Option<i64>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station {
//! #     pub id: i64, pub name: String, pub floors: Option<i32>,
//! #     #[fk(Region)] pub region_id: i64,
//! # }
//! # #[derive(Debug, Row)]
//! # #[row(of = Station)]
//! # pub struct Busy { #[row(from = region_id)] pub region: i64, pub floors: Option<i32> }
//! async fn f(db: &Db, busy: &Cte<Busy>) -> Result<(), zeste::db::Error> {
//!     let query = Query::<Region>::new().with(busy).select(busy.c().floors());
//!     let _: Vec<(i32,)> = db.rows(&query.into_select()).await?;
//!     Ok(())
//! }
//! // error: a `std::option::Option<i32>` cannot be read as a `i32`
//! ```
//!
//! A CTE of a tuple: its columns have no names.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region {
//! #     pub id: i64, pub name: String,
//! #     #[fk(Region, name = parent, on_delete = set_null)] pub parent_id: Option<i64>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station {
//! #     pub id: i64, pub name: String, pub floors: Option<i32>,
//! #     #[fk(Region)] pub region_id: i64,
//! # }
//! fn f() {
//!     let _ = Cte::of("busy", Query::<Station>::new().select(Station::region_id()));
//! }
//! // error: `(i64,)` does not name a CTE's columns
//! ```
//!
//! A row without a model given a column of another type:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region {
//! #     pub id: i64, pub name: String,
//! #     #[fk(Region, name = parent, on_delete = set_null)] pub parent_id: Option<i64>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station {
//! #     pub id: i64, pub name: String, pub floors: Option<i32>,
//! #     #[fk(Region)] pub region_id: i64,
//! # }
//! # #[derive(Debug, Row)]
//! # #[row(cte)]
//! # pub struct Below { pub id: i64, pub depth: i64 }
//! fn f() {
//!     let _ = Query::<Region>::new().select(Below::columns((Region::id(), Region::name())));
//! }
//! // error: a `std::string::String` cannot be read as a `i64`
//! ```
//!
//! A row without a model given too few columns:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region {
//! #     pub id: i64, pub name: String,
//! #     #[fk(Region, name = parent, on_delete = set_null)] pub parent_id: Option<i64>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station {
//! #     pub id: i64, pub name: String, pub floors: Option<i32>,
//! #     #[fk(Region)] pub region_id: i64,
//! # }
//! # #[derive(Debug, Row)]
//! # #[row(cte)]
//! # pub struct Below { pub id: i64, pub depth: i64 }
//! fn f() {
//!     let _ = Query::<Region>::new().select(Below::columns(Region::id()));
//! }
//! // error: `Below` does not read the columns `(i64,)`
//! ```
//!
//! A row without a model, with a source:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region {
//! #     pub id: i64, pub name: String,
//! #     #[fk(Region, name = parent, on_delete = set_null)] pub parent_id: Option<i64>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station {
//! #     pub id: i64, pub name: String, pub floors: Option<i32>,
//! #     #[fk(Region)] pub region_id: i64,
//! # }
//! #[derive(Debug, Row)]
//! #[row(cte)]
//! pub struct Below {
//!     #[row(from = parent_id)]
//!     pub id: i64,
//! }
//! // error: a row without a model has no `from` nor `expr`: its columns are given to `Below::columns((…))`
//! ```
//!
//! A row without a model, with a name on the wire:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region {
//! #     pub id: i64, pub name: String,
//! #     #[fk(Region, name = parent, on_delete = set_null)] pub parent_id: Option<i64>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station {
//! #     pub id: i64, pub name: String, pub floors: Option<i32>,
//! #     #[fk(Region)] pub region_id: i64,
//! # }
//! #[derive(Debug, Row)]
//! #[row(cte)]
//! pub struct Below {
//!     #[row(name = "key")]
//!     pub id: i64,
//! }
//! // error: a row without a model is not sent, and has no name on the wire
//! ```
//!
//! A row of a model and without one:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # pub struct Region {
//! #     pub id: i64, pub name: String,
//! #     #[fk(Region, name = parent, on_delete = set_null)] pub parent_id: Option<i64>,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station {
//! #     pub id: i64, pub name: String, pub floors: Option<i32>,
//! #     #[fk(Region)] pub region_id: i64,
//! # }
//! #[derive(Debug, Row)]
//! #[row(of = Region, cte)]
//! pub struct Below {
//!     pub id: i64,
//! }
//! // error: a row reads a model's queries (`of = Model`) or describes a CTE's columns (`cte`), not both
//! ```
