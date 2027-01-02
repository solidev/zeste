//! The compile errors of a model read with values beside it
//! ([`Query::also`](crate::query::Query::also)), as doctests: a baseline
//! that compiles, then each mistake, which must not. Hidden from the
//! documentation; `tests/errors.rs` holds each to its `// error:` comment.
//!
//! ```
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, pub platforms: i32 }
//! async fn read(db: &Db) -> Result<(), zeste::db::Error> {
//!     let stations = Query::<Station>::new();
//!     let one: Vec<(Station, String)> =
//!         db.rows(&stations.clone().also(Station::name().upper())).await?;
//!     let two: Vec<(Station, (String, i32))> =
//!         db.rows(&stations.also((Station::name(), Station::platforms()))).await?;
//!     # let _ = (one, two);
//!     Ok(())
//! }
//! ```
//!
//! An `integer` read as an `i64`:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, pub platforms: i32 }
//! async fn read(db: &Db) -> Result<(), zeste::db::Error> {
//!     let query = Query::<Station>::new().also(Station::platforms());
//!     let rows: Vec<(Station, i64)> = db.rows(&query).await?;
//!     Ok(())
//! }
//! // error: `?` operator has incompatible types
//! ```
//!
//! A value of Rust, which is no column:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, pub platforms: i32 }
//! fn read() {
//!     let _ = Query::<Station>::new().also(3);
//! }
//! // error: `{integer}` is not what a query selects
//! ```
//!
//! A list whose types are not said:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::SelectItem;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub name: String, pub platforms: i32 }
//! fn read(items: Vec<SelectItem>) {
//!     let _ = Query::<Station>::new().also(items);
//! }
//! // error: `also` cannot tell the types of these values
//! ```
