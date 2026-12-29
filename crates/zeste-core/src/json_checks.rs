//! The compile errors of JSON columns (`Json<T>`, `#[zeste::json]`, their
//! paths), as doctests: a baseline that compiles, then each mistake.
//! Hidden from the documentation; `tests/errors.rs` holds each to its
//! `// error:` comment.
//!
//! The baseline: any JSON, a typed one and its paths (serde's names, a
//! default, an `Option`, a flattened struct, a skipped key, a typed key),
//! a tagged enum held whole.
//!
//! ```
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_storage")]
//! pub struct Storage { pub id: StorageId }
//!
//! #[zeste::json]
//! #[derive(Debug, Clone, Default, PartialEq)]
//! pub struct Place { pub city: String }
//!
//! #[zeste::json]
//! #[derive(Debug, Clone, Default, PartialEq)]
//! #[serde(rename_all = "camelCase")]
//! pub struct Stats {
//!     /// Bill lines of the last six months.
//!     pub bill_items: i64,
//!     #[serde(default)]
//!     pub lines: i32,
//!     pub note: Option<String>,
//!     pub storage: Option<StorageId>,
//!     #[serde(flatten)]
//!     pub place: Place,
//!     #[serde(skip)]
//!     pub cache: i64,
//! }
//!
//! #[zeste::json]
//! #[derive(Debug, Clone, PartialEq)]
//! #[serde(tag = "op")]
//! pub enum Matcher { Exact { value: String }, Any }
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_mapping")]
//! pub struct Mapping {
//!     pub id: i64,
//!     #[column(default = Json::default(), db_default = "'{}'::jsonb")]
//!     pub stats: Json<Stats>,
//!     pub matcher: Option<Json<Matcher>>,
//!     pub raw: Json,
//! }
//!
//! let stats = Mapping::stats();
//! let _: Cond = stats.bill_items().gt(0)
//!     & stats.lines().eq(3)
//!     & stats.note().is_null()
//!     & stats.place().city().eq("Rennes")
//!     & stats.storage().eq(Storage::id())
//!     & Mapping::matcher().is_not_null()
//!     & Mapping::raw().has_key("kind");
//! let _ = Update::<Mapping>::new()
//!     .set(Mapping::stats(), Json(Stats::default()))
//!     .filter(stats.bill_items().lt(1));
//! ```
//!
//! A column of `serde_json::Value`: any JSON is spelt `Json`.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_mapping")]
//! pub struct Mapping {
//!     pub id: i64,
//!     pub raw: zeste::__private::serde_json::Value,
//!     // error: a JSON column is `Json` (any JSON) or `Json<T>` (a type of yours), not `serde_json::Value`: write `Json` (zeste::prelude::Json)
//! }
//! ```
//!
//! A type without paths in a typed column:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
//! pub struct Stats { pub lines: i64 }
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_mapping")]
//! pub struct Mapping {
//!     pub id: i64,
//!     pub stats: Json<Stats>,
//!     // error: `Stats` has no JSON paths: it cannot be held in a `Json<..>` column
//! }
//! ```
//!
//! A key that does not exist:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[zeste::json]
//! # #[derive(Debug, Clone, Default, PartialEq)]
//! # pub struct Stats { pub lines: i64 }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_mapping")]
//! # pub struct Mapping { pub id: i64, pub stats: Json<Stats> }
//! let _ = Mapping::stats().line().gt(0);
//! // error: no method named `line` found for struct `JsonRoot<Stats, zeste::prelude::NotNull>` in the current scope
//! ```
//!
//! A key compared with a value of another type:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[zeste::json]
//! # #[derive(Debug, Clone, Default, PartialEq)]
//! # pub struct Stats { pub lines: i64 }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_mapping")]
//! # pub struct Mapping { pub id: i64, pub stats: Json<Stats> }
//! let _ = Mapping::stats().lines().eq("many");
//! // error: a `i64` column cannot be compared with `&str`
//! ```
//!
//! A key written by a function: what is stored is not known.
//!
//! ```compile_fail
//! #[zeste::json]
//! #[derive(Debug, Clone, Default, PartialEq)]
//! pub struct Stats {
//!     #[serde(serialize_with = "as_text")]
//!     #[schema(as = String)]
//!     pub lines: i64,
//!     // error: `#[serde(serialize_with)]`: the JSON stored for this key is the function's, which JSON paths cannot follow; skip it (`#[serde(skip)]`) or store a type of its own
//! }
//! fn as_text<S: zeste::__private::serde::Serializer>(n: &i64, s: S) -> Result<S::Ok, S::Error> {
//!     s.serialize_str(&n.to_string())
//! }
//! ```
//!
//! A type stored as another one:
//!
//! ```compile_fail
//! #[zeste::json]
//! #[derive(Debug, Clone, Default, PartialEq)]
//! #[serde(into = "String")]
//! pub struct Code { pub text: String }
//! // error: `#[serde(into = ..)]` stores another type's JSON: JSON paths cannot follow it; hold that type in the column
//! impl From<Code> for String { fn from(c: Code) -> String { c.text } }
//! ```
//!
//! A generic type:
//!
//! ```compile_fail
//! #[zeste::json]
//! #[derive(Debug, Clone, Default, PartialEq)]
//! pub struct Counted<T> { pub items: T }
//! // error: `JsonPaths` on a generic type is not offered: hold a type without parameters in a JSON column (a struct of each kind)
//! ```
//!
//! A key of a JSON column set alone: a write sets the column.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[zeste::json]
//! # #[derive(Debug, Clone, Default, PartialEq)]
//! # pub struct Stats { pub lines: i64 }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_mapping")]
//! # pub struct Mapping { pub id: i64, pub stats: Json<Stats> }
//! let _ = Update::<Mapping>::new().set(Mapping::stats().lines(), 3);
//! // error: `zeste::prelude::Typed<i64>` is not a column of type `_`
//! ```
//!
//! A list of one model's keys given another's:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_storage")]
//! # pub struct Storage { pub id: StorageId }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_family")]
//! # pub struct Family { pub id: FamilyId }
//! # #[zeste::json]
//! # #[derive(Debug, Clone, Default, PartialEq)]
//! # pub struct Stats { pub storages: Vec<StorageId> }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_mapping")]
//! # pub struct Mapping { pub id: i64, pub stats: Json<Stats> }
//! fn families(family: FamilyId) -> Cond {
//!     Mapping::stats().storages().contains([family])
//!     // error: these are not values of the JSON list's type: a list of one type is compared with values of that type only
//! }
//! ```
//!
//! A map keyed by what is not a JSON object's key:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use std::collections::BTreeMap;
//! #[zeste::json]
//! #[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
//! pub struct Place { pub city: String }
//!
//! #[zeste::json]
//! #[derive(Debug, Clone, Default, PartialEq)]
//! pub struct Stats { pub by_place: BTreeMap<Place, i64> }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_mapping")]
//! # pub struct Mapping { pub id: i64, pub stats: Json<Stats> }
//! // error: `Place` cannot key a map held in a JSON column
//! // error: `Place` cannot be a key of a JSON object
//! ```
