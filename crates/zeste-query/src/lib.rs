//! zeste-query: query building.
//!
//! Typed columns and paths, query shape decided at runtime.
//! This crate knows no database driver: it renders a [`Sql`] (text +
//! parameters) for a given [`Dialect`].
//!
//! - [`meta`]: what the derives will emit (table, columns, hops);
//! - [`path`]: typed paths and comparison operators;
//! - [`expr`]: the `Expr` / `Cond` algebra;
//! - [`query`]: `Query`, `Select`, CTEs;
//! - [`render`]: the join resolver and the rendering;
//! - [`sql_type`]: the SQL type of a Rust type, what a cast names.

#![warn(missing_docs)]
// No new panic in the code a request or a job runs (the book, "Working on
// zeste"): each one left says why it cannot happen, where it is allowed.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented
    )
)]

mod binary;
pub mod choices;
pub mod dialect;
pub mod error;
pub mod expr;
pub mod func;
pub mod geo;
pub mod grants;
#[cfg(feature = "i18n")]
pub mod i18n;
pub mod interval;
pub mod json;
pub mod key;
pub mod lint;
pub mod meta;
pub mod object;
pub mod path;
pub mod query;
pub mod relation;
pub mod render;
pub mod row;
pub mod rrf;
pub mod sql_type;
#[cfg(test)]
mod testing;
pub mod text_search;
pub mod translate;
pub mod tree;
pub mod value;
pub mod vector;
pub mod writes;

/// What starts a value's error message meant for the client: an input
/// answers it as the field's error (a geometry's "a ring has four
/// positions or more…"), where other messages are "Invalid value.".
pub const FOR_THE_CLIENT: &str = "zeste: ";

pub use binary::Bytes;
pub use choices::{EnumType, TextChoices};
pub use dialect::Dialect;
pub use error::Error;
pub use expr::{Cond, Expr, Op, PathRef, tables_read};
pub use grants::{Grantee, Grants, GroupKeys, HasGrants, LevelSet, Levels, UserKey, UserKeyed};
pub use interval::Interval;
/// The crate of dates and times (`civil::Date`, `Timestamp`…), and of time
/// zones: `.in_zone(jiff::tz::get!("Europe/Paris"))`.
pub use jiff;
pub use json::check::JsonCheck;
pub use json::{
    IntoColumn, Json, JsonAny, JsonAt, JsonColumn, JsonDefault, JsonItems, JsonKey, JsonList,
    JsonMap, JsonPaths, JsonRoot,
};
pub use key::{
    Ch, ColumnType, ColumnValue, KEY_TABLE, Key, KeyColumn, KeyFor, KeyKind, KeyOf, KeyTag,
    KeyType, Keyed, RawKeyOf, TableKey, TypedKey, UuidKeys, table_hash,
};
pub use meta::{
    CheckDef, Choices, ColumnDef, DEFAULT_DATABASE, Declared, ElsewhereTable, Hop, HopKind,
    IndexDef, Link, LinkTable, Model, Navigable, OnDelete, OwnTable, Reference, RelationDef,
    Required, Schema, Table, UniqueDef, Unscoped, VectorIndexDef,
};
pub use object::{ArrayText, ArrayTexts, By, ColumnOf, Match, Object, Unique};
pub use path::{
    Aggregate, Aliased, Averaged, ChoiceOf, Column, Compared, Many, NotNull, Null, Nullity,
    Operand, OrderItem, Path, Prefix, ReadAs, ReadsRow, Related, SelectItem, SelectList, Single,
    Summable, TrigramFeature, Typed, Untyped, like_escape,
};
pub use path::{DatePart, Moment, Temporal, TimePart, Unit, Zoned};
pub use query::{
    Also, Beside, ChunkRow, Conflicts, Cte, CteRef, CteRows, Delete, Extra, Insert, ModelRows,
    OrderKeys, Output, Query, Readable, Select, Selected, TextColumns, Union, UnionRow, Unite,
    Update,
};
#[doc(hidden)]
pub use query::{ModelAndTuple, ModelAndValue, Whole};
pub use relation::{KeyByTable, Relation, names_hold, same_name};
pub use render::Sql;
pub use row::{CteRow, Fits, ModelPath, Present, RowColumns, RowOf, ToOne};
pub use sql_type::SqlType;
pub use tree::Tree;
/// The crate of `uuid` keys and columns.
pub use uuid;
pub use value::{ToValue, Value};
pub use writes::{ModelBehaviour, ModelWrites};

/// Dialect used by `Query::to_sql()`. Only exists if a dialect feature is
/// enabled; otherwise pass the dialect to `Query::render()`.
#[cfg(feature = "postgres")]
pub type DefaultDialect = dialect::Postgres;
