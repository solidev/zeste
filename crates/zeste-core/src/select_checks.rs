//! The compile errors of the rows read from a query that selects columns,
//! as doctests: a baseline that compiles, then each mistake, which must
//! not. Hidden from the documentation; `cargo test --doc -p zeste` runs
//! them, and `tests/errors.rs` holds each to its `// error:` comment.
//!
//! The baseline: a column, a count, a largest value; each read as its
//! type, or as an `Option` of it. A query that selects is still a query:
//! it is filtered and ordered after its `select` as before, and counted.
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, pub platforms: i32 }
//! async fn read(db: &Db) -> Result<(), zeste::db::Error> {
//!     let query: Query<Station, (String, i32)> = Query::<Station>::new()
//!         .select((Station::name(), Station::platforms()))
//!         .filter(Station::platforms().ge(2))
//!         .order_by([Station::name().asc()]);
//!     let _groups = db.count(&query).await?;
//!     let rows: Vec<(String, i32)> = db.rows(&query.into_select()).await?;
//!     let nullable: Vec<(Option<String>, Option<i32>)> = db
//!         .rows(&Query::<Station>::new()
//!             .select((Station::name(), Station::platforms()))
//!             .into_select())
//!         .await?;
//!
//!     let totals = Query::<Station>::new()
//!         .select((func::count(), func::max(Station::platforms())))
//!         .into_select();
//!     let totals: Vec<(i64, Option<i32>)> = db.rows(&totals).await?;
//!
//!     // One column: a tuple of one.
//!     let names: Vec<(String,)> =
//!         db.rows(&Query::<Station>::new().select(Station::name()).into_select()).await?;
//!
//!     // A row type of one's own, or columns given without their types:
//!     // read as asked, unchecked.
//!     let raw = Query::<Station>::new().select(Station::platforms()).into_select().unchecked();
//!     let _wide: Vec<(i64,)> = db.rows(&raw).await?;
//!     # let _ = (rows, nullable, totals, names);
//!     Ok(())
//! }
//! ```
//!
//! An `integer` column read as an `i64`: it compiled, and failed when a
//! row came.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, pub platforms: i32 }
//! async fn read(db: &Db) -> Result<(), zeste::db::Error> {
//!     let select = Query::<Station>::new()
//!         .select((Station::name(), Station::platforms()))
//!         .into_select();
//!     let rows: Vec<(String, i64)> = db.rows(&select).await?;
//!     Ok(())
//! }
//! // error: a `i32` cannot be read as a `i64`
//! ```
//!
//! A count read as an `i32`:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, pub platforms: i32 }
//! async fn read(db: &Db) -> Result<(), zeste::db::Error> {
//!     let select = Query::<Station>::new().select(func::count()).into_select();
//!     let rows: Vec<(i32,)> = db.rows(&select).await?;
//!     Ok(())
//! }
//! // error: a `i64` cannot be read as a `i32`
//! ```
//!
//! A sum, which may be null, read as an `Option<i32>` (the sum of an
//! `integer` is a `bigint`): the same sentence, though an `Option` of a
//! raw key may also read a typed key's column.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, pub platforms: i32 }
//! async fn read(db: &Db) -> Result<(), zeste::db::Error> {
//!     let select = Query::<Station>::new()
//!         .select(func::sum(Station::platforms()))
//!         .into_select();
//!     let rows: Vec<(Option<i32>,)> = db.rows(&select).await?;
//!     Ok(())
//! }
//! // error: a `std::option::Option<i64>` cannot be read as a `std::option::Option<i32>`
//! ```
//!
//! More columns selected than read:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, pub platforms: i32 }
//! async fn read(db: &Db) -> Result<(), zeste::db::Error> {
//!     let select = Query::<Station>::new()
//!         .select((Station::id(), Station::name(), Station::platforms()))
//!         .into_select();
//!     let rows: Vec<(i64, String)> = db.rows(&select).await?;
//!     Ok(())
//! }
//! // error: the rows of this query are `(i64, std::string::String, i32)`, and cannot be read as `(i64, std::string::String)`
//! ```
//!
//! Two branches of a union that do not select the same:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, pub platforms: i32 }
//! let both = Query::<Station>::new()
//!     .select(Station::id())
//!     .union_all(Query::<Station>::new().select(Station::name()));
//! // error: `zeste::prelude::Query<Station, (i64,)>` and `zeste::prelude::Query<Station, (std::string::String,)>` are not two branches of one union
//! ```
//!
//! An extra value, declared once with its type, set and read by its
//! constant:
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, pub platforms: i32 }
//! const SCORE: Extra<i64> = Extra::new("score");
//!
//! let found = SCORE.union([
//!     (Query::<Station>::new().filter(Station::platforms().gt(4)), func::int(2)),
//!     (Query::<Station>::new(), func::int(1)),
//! ]);
//! let best = found.order_by([SCORE.value().desc()]);
//! ```
//!
//! Set to a value of another type:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, pub platforms: i32 }
//! const SCORE: Extra<i64> = Extra::new("score");
//! let scored = Query::<Station>::new().extra(SCORE, func::text("high"));
//! // The compiler's own words: a `Typed<String>` where a `Typed<i64>` is expected.
//! // error: mismatched types
//! ```
//!
//! A union of one branch:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, pub platforms: i32 }
//! const SCORE: Extra<i64> = Extra::new("score");
//! let alone = SCORE.union([(Query::<Station>::new(), func::int(1))]);
//! // error: a union has two branches or more (sixteen at most)
//! ```
//!
//! A model read partially: its columns by their paths, read as the model,
//! written by the columns it read.
//!
//! ```
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, pub platforms: i32 }
//! async fn rename(db: &Db) -> Result<(), zeste::db::Error> {
//!     let query = Query::<Station>::new();
//!     let mut light = db.all_partial(&query, (Station::id(), Station::name())).await?;
//!     let station = &mut light[0];
//!     station.change(|s| s.name = s.name.to_uppercase());
//!     station.update(db, &[StationColumn::Name]).await?;
//!     Ok(())
//! }
//! ```
//!
//! Saved whole: what it did not read would be written over the row.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, pub platforms: i32 }
//! async fn rename(db: &Db) -> Result<(), zeste::db::Error> {
//!     let query = Query::<Station>::new();
//!     let mut light = db.all_partial(&query, (Station::id(), Station::name())).await?;
//!     light[0].save(db).await?;
//!     Ok(())
//! }
//! // The compiler's own words: a partial model is read as its model, not written as one.
//! // error: cannot borrow data in dereference of `Partial<Station>` as mutable
//! ```
//!
//! A column the model does not have:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, pub platforms: i32 }
//! async fn read(db: &Db) -> Result<(), zeste::db::Error> {
//!     let query = Query::<Station>::new();
//!     let light = db.all_partial(&query, (Station::id(), Station::nmae())).await?;
//!     Ok(())
//! }
//! // The compiler's own words.
//! // error: named `nmae` found for struct `Station`
//! ```
//!
//! More than twelve columns in a tuple:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, pub platforms: i32 }
//! let id = Station::id;
//! let wide = Query::<Station>::new().select((
//!     id(), id(), id(), id(), id(), id(), id(), id(), id(), id(), id(), id(), id(),
//! ));
//! // error: is not what a query selects
//! ```
