//! The compile errors of paths that know what may be null and what
//! crosses a relation to many, as doctests: a baseline that compiles,
//! then each mistake. Hidden from the documentation; `tests/errors.rs`
//! holds each to its `// error:` comment.
//!
//! The models: a region, its stations (a reverse relation), and a
//! station's manager, a nullable key.
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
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
//! async fn read(db: &Db) -> Result<(), zeste::db::Error> {
//!     // Nothing written: the rows are inferred, with what may be null.
//!     let query = Query::<Station>::new()
//!         .select((Station::name(), Station::floors(), Station::region().name(), Station::manager().name()))
//!         .filter(Station::name().icontains("gare"))
//!         .order_by([Station::name().asc()]);
//!     let rows = db.rows(&query).await?;
//!     let _: &Vec<(String, Option<i32>, String, Option<String>)> = &rows;
//!
//!     // Through a relation to many: some row, in a filter.
//!     let busy = Query::<Region>::new()
//!         .filter(Region::stations().name().icontains("nord"))
//!         .select((Region::name(), Region::stations().rows().count(), Region::stations().max(|s| s.floors())));
//!     let _: Vec<(String, i64, Option<i32>)> = db.rows(&busy).await?;
//!
//!     // `is_null` where it means one thing.
//!     let _ = Query::<Station>::new().filter(Station::manager().phone().is_null());
//!     let _ = Query::<Region>::new().filter(!Region::stations().any(|s| s.floors().is_not_null()));
//!     Ok(())
//! }
//! ```
//!
//! A nullable column read as a value, the tuple written:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, pub floors: Option<i32> }
//! async fn read(db: &Db) -> Result<(), zeste::db::Error> {
//!     let select = Query::<Station>::new().select((Station::name(), Station::floors())).into_select();
//!     let rows: Vec<(String, i32)> = db.rows(&select).await?;
//!     Ok(())
//! }
//! // error: a `std::option::Option<i32>` cannot be read as a `i32`
//! ```
//!
//! The same, inferred, then used as a value:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, pub floors: Option<i32> }
//! async fn read(db: &Db) -> Result<i32, zeste::db::Error> {
//!     let rows = db.rows(&Query::<Station>::new().select((Station::name(), Station::floors()))).await?;
//!     Ok(rows[0].1)
//! }
//! // error: mismatched types
//! ```
//!
//! A column through a nullable key, read as a value:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_person")]
//! # pub struct Person { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, #[fk(Person, on_delete = set_null)] pub manager_id: Option<i64> }
//! async fn read(db: &Db) -> Result<(), zeste::db::Error> {
//!     let select = Query::<Station>::new().select(Station::manager().name()).into_select();
//!     let rows: Vec<(String,)> = db.rows(&select).await?;
//!     Ok(())
//! }
//! // error: a `std::option::Option<std::string::String>` cannot be read as a `std::string::String`
//! ```
//!
//! `is_null` through a relation to many:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_region")]
//! # #[reverse(name = stations, model = Station, fk = "region_id")]
//! # pub struct Region { pub id: i64 }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub floors: Option<i32>, #[fk(Region)] pub region_id: i64 }
//! let _ = Query::<Region>::new().filter(Region::stations().floors().is_null());
//! // error: `is_null` through a relation to many is ambiguous
//! ```
//!
//! A helper written for a column, given a nullable one:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub floors: Option<i32> }
//! fn since(column: Path<i32>, day: i32) -> Cond {
//!     column.ge(day)
//! }
//! let _ = Query::<Station>::new().filter(since(Station::floors(), 0));
//! // error: mismatched types
//! ```
//!
//! The same helper, written for any column: one more parameter.
//!
//! ```
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub floors: Option<i32> }
//! fn since<N>(column: Path<i32, N>, day: i32) -> Cond {
//!     column.ge(day)
//! }
//! let _ = Query::<Station>::new().filter(since(Station::floors(), 0));
//! ```
