//! JSON columns: [`Json<T>`](Json), a `jsonb` column holding a `T` read
//! and written by serde (`Json` alone: any JSON).
//!
//! - `column.rs`: the type, what it derefs to, how it is written
//!   ([`ToValue`](crate::ToValue)) and its SQL type;
//! - `node.rs`: [`JsonAt`], a place in the column, what every node holds
//!   and does (`is_null`, `value`, `contains_json`, `eq`, a key's node);
//! - `paths.rs`: [`JsonPaths`], a type's node (a scalar's `Typed`, an
//!   `Option`'s), and [`JsonDefault`];
//! - `root.rs`: [`JsonRoot`], what a column's function gives, and
//!   [`IntoColumn`], the column a write sets;
//! - `list.rs`: [`JsonList`], a list's node (`contains`, `overlaps`,
//!   `len`, `at`);
//! - `map.rs`: [`JsonMap`], a map's node (`get`, `has_key`…), and
//!   [`JsonKey`], what keys one;
//! - `any.rs`: [`JsonAny`], the node of any JSON (`has_key`, `path`,
//!   `text`, `contains`);
//! - [`check`]: what `zeste dbcheck` reads a column's rows with;
//! - `postgres.rs`: its binary form (`FromSql`, `ToSql`), a value that is
//!   not a `T` read with serde's path to the mistake.

mod any;
pub mod check;
mod column;
mod list;
mod map;
mod node;
mod paths;
#[cfg(feature = "postgres")]
mod postgres;
mod root;

pub use any::JsonAny;
pub use column::Json;
pub use list::{JsonItems, JsonList};
pub use map::{JsonKey, JsonMap};
pub use node::JsonAt;
pub use paths::{JsonDefault, JsonPaths};
pub use root::{IntoColumn, JsonColumn, JsonRoot};

#[cfg(test)]
mod tests;
