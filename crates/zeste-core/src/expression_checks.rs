//! The compile errors of expressions (the parts of dates, functions of
//! several values, conditional values, aggregates with a filter), as
//! doctests: a baseline that compiles, then each mistake. Hidden from the
//! documentation; `tests/errors.rs` holds each to its `// error:` comment.
//!
//! The baseline: a journey, its date, its moment, its text.
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::query::{Unit, func};
//! # use zeste::query::jiff::{self, civil::Date, Timestamp};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_journey")]
//! # pub struct Journey { pub id: i64, pub code: String, pub day: Date, pub departs_at: Timestamp }
//! let _ = Query::<Journey>::new()
//!     .filter(Journey::departs_at().year().eq(2026) & Journey::day().month().ge(6))
//!     .select((Journey::departs_at().in_zone(jiff::tz::get!("Europe/Paris")).hour(), Journey::day().trunc(Unit::Month)));
//! ```
//!
//! A date has no hour:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::jiff::civil::Date;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_journey")]
//! # pub struct Journey { pub id: i64, pub day: Date }
//! let _ = Journey::day().hour();
//! // error: `zeste::zeste_db::jiff::civil::Date` has no time of day: no hour, minute or second
//! ```
//!
//! A text has no year:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_journey")]
//! # pub struct Journey { pub id: i64, pub code: String }
//! let _ = Journey::code().year();
//! // error: `std::string::String` is not a date nor a moment: it has no year, month or day
//! ```
//!
//! A moment without a zone is read in none:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::jiff;
//! # use zeste::query::jiff::civil::DateTime;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_journey")]
//! # pub struct Journey { pub id: i64, pub local: DateTime }
//! let _ = Journey::local().in_zone(jiff::tz::get!("Europe/Paris"));
//! // error: `zeste::zeste_db::jiff::civil::DateTime` is not a moment with a time zone: `in_zone` reads a `Timestamp`
//! ```
//!
//! A zone that does not exist:
//!
//! ```compile_fail
//! # use zeste::query::jiff;
//! let _ = jiff::tz::get!("Europe/Pari");
//! // error: unexpected end of input, could not find time zone `Europe/Pari` in bundled tzdb
//! ```
//!
//! A number in a `concat`, which takes texts: the conversion is written
//! (`.cast::<String>()`).
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub code: String, pub platforms: i32 }
//! let _ = func::concat((Station::code(), Station::platforms()));
//! // error: `zeste::prelude::Path<i32>` is not a value of type `std::string::String`
//! ```
//!
//! Two values of different types in a `coalesce`:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_station")]
//! # pub struct Station { pub id: i64, pub code: String, pub platforms: Option<i32> }
//! let _ = func::coalesce((Station::platforms(), "none"));
//! // error: `&str` is not a value of type `i32`
//! ```
//!
//! A branch of a `case` of another type than the first:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_wagon")]
//! # pub struct Wagon { pub id: i64, pub kind: String, pub capacity: i32 }
//! let _ = func::case().when(Wagon::kind().eq("seats"), Wagon::capacity()).default("none");
//! // error: `&str` is not a value of type `i32`
//! ```
//!
//! A `case` without a default read as a value, not an `Option`:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_wagon")]
//! # pub struct Wagon { pub id: i64, pub kind: String, pub capacity: i32 }
//! async fn read(db: &Db) -> Result<(), zeste::db::Error> {
//!     let seats = func::case().when(Wagon::kind().eq("seats"), Wagon::capacity()).end();
//!     let rows: Vec<(i32,)> = db.rows(&Query::<Wagon>::new().select(seats).into_select()).await?;
//!     Ok(())
//! }
//! // error: a `std::option::Option<i32>` cannot be read as a `i32`
//! ```
//!
//! A branch through a relation to many, whose rows each have a value:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_train")]
//! # #[reverse(name = wagons, model = Wagon, fk = "train_id")]
//! # pub struct Train { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_wagon")]
//! # pub struct Wagon { pub id: i64, #[fk(Train)] pub train_id: i64, pub capacity: i32 }
//! let _ = func::case().when(Train::name().eq("x"), Train::wagons().capacity()).default(0);
//! // error: a branch of a `case` through a relation to many is not one value
//! ```
//!
//! A filter on what is not an aggregate (`FILTER` is an aggregate's):
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::func;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_wagon")]
//! # pub struct Wagon { pub id: i64, pub kind: String, pub capacity: i32 }
//! let _ = (Wagon::capacity() + 1).filter(Wagon::kind().eq("seats"));
//! // error: a filter (`FILTER (WHERE …)`) is an aggregate's: `zeste::prelude::Typed<i32, _>` is not one
//! ```
//!
//! An interval plus a number: of what unit? An interval is added
//! (`Interval::minutes(5)`).
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::db::types::Interval;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_stop")]
//! # pub struct Stop { pub id: i64, pub dwell: Interval }
//! let _ = Stop::dwell() + 5i64;
//! // error: cannot add `i64` to `zeste::prelude::Path<zeste::zeste_query::Interval>`
//! ```
//!
//! A moment minus a date:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::query::jiff::{civil::Date, Timestamp};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_journey")]
//! # pub struct Journey { pub id: i64, pub day: Date, pub departs_at: Timestamp }
//! let _ = Journey::departs_at() - Journey::day();
//! // error: cannot subtract `zeste::prelude::Path<zeste::zeste_db::jiff::civil::Date>` from `zeste::prelude::Path<zeste::zeste_db::jiff::Timestamp>`
//! ```
//!
//! A function declared with `zeste::sql_function!` takes, where an
//! argument is declared `T` (not `Option<T>`), a value never null:
//!
//! ```
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_journey")]
//! # pub struct Journey { pub id: i64, pub code: String, pub note: Option<String> }
//! zeste::sql_function!(pub initials(String) -> String);
//! zeste::sql_function!(pub folded(Option<String>) -> String);
//! let _ = Query::<Journey>::new()
//!     .filter(initials(Journey::code()).eq("AB") & folded(Journey::note()).eq("X"));
//! ```
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_journey")]
//! # pub struct Journey { pub id: i64, pub note: Option<String> }
//! zeste::sql_function!(pub initials(String) -> String);
//! let _ = initials(Journey::note());
//! // error: a value that may be null is given to an argument the SQL function declares never null
//! ```

/// Without zeste's feature `trigram`, a text's `similarity` does not
/// compile, and says which feature to turn on. Built without it.
///
/// ```compile_fail
/// # use zeste::prelude::*;
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_journey")]
/// # pub struct Journey { pub id: i64, pub code: String }
/// let _ = Journey::code().similarity("AB12");
/// // error: trigram similarity needs zeste's feature `trigram`: `zeste = { version = "…", features = ["trigram"] }`
/// ```
#[cfg(not(feature = "trigram"))]
pub mod trigram_without_the_feature {}

/// Without zeste's feature `vector`, a vector's distance does not compile,
/// and says which feature to turn on. Built without it.
///
/// ```compile_fail
/// # use zeste::prelude::*;
/// # use zeste::db::types::Vector;
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_chunk")]
/// # pub struct Chunk { pub id: i64, #[column(sql = "vector(3)")] pub embedding: Vector }
/// let _ = Chunk::embedding().cosine_distance(Vector(vec![1.0, 0.0, 0.0]));
/// // error: vector distances need zeste's feature `vector`: `zeste = { version = "…", features = ["vector"] }`
/// ```
#[cfg(not(feature = "vector"))]
pub mod vector_without_the_feature {}

/// Without zeste's feature `vector`, a vector index's scan settings do not
/// compile either. Built without it.
///
/// ```compile_fail
/// # use zeste::prelude::*;
/// # use zeste::query::vector::VectorScan;
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_chunk")]
/// # pub struct Chunk { pub id: i64 }
/// let _ = Query::<Chunk>::new().vector_scan(VectorScan::hnsw().ef_search(100));
/// // error: a vector index's scan needs zeste's feature `vector`: `zeste = { version = "…", features = ["vector"] }`
/// ```
#[cfg(not(feature = "vector"))]
pub mod vector_scan_without_the_feature {}
