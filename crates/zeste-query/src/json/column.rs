//! [`Json<T>`](Json): the type of a JSON column.

use crate::sql_type::SqlType;
use crate::value::{ToValue, Value};

/// A `jsonb` column holding a `T`, read and written by serde; `Json`
/// alone (`Json<serde_json::Value>`) holds any JSON.
///
/// ```ignore
/// # // from: examples/queries/src/models/station.rs#json-column
/// #[column(default = Json::default(), db_default = "'{}'::jsonb")]
/// pub facilities: Json<Facilities>,
/// ```
///
/// `station.facilities.bicycles` reads through `Deref`; `Json(facilities)`
/// or `facilities.into()` builds one, `station.facilities.0` takes it out. It is sent and
/// read as `T` is (serde's `transparent`). `Option<Json<T>>` is SQL's
/// `NULL`, never JSON's `null`.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize,
)]
#[serde(transparent)]
pub struct Json<T = serde_json::Value>(pub T);

impl<T> std::ops::Deref for Json<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T> std::ops::DerefMut for Json<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.0
    }
}

impl<T> From<T> for Json<T> {
    fn from(value: T) -> Json<T> {
        Json(value)
    }
}

impl<T> Json<T> {
    /// The value it holds.
    pub fn into_inner(self) -> T {
        self.0
    }
}

/// Written as its JSON. serde fails only on a map whose keys are neither
/// texts nor numbers, which a typed path refuses when compiling (its
/// keys are `JsonKey`s); such a value would be written
/// as JSON's `null`, and refused by a `NOT NULL` column's reader.
impl<T: serde::Serialize> ToValue for Json<T> {
    fn to_value(self) -> Value {
        Value::Json(serde_json::to_value(&self.0).unwrap_or(serde_json::Value::Null))
    }
}

/// A JSON column is a `jsonb` (`#[column(sql = "json")]` for a `json`).
impl<T> SqlType for Json<T> {
    const SQL: &'static str = "jsonb";
}

/// Any JSON is written to a `Json` column as it is.
impl crate::path::Operand<Json> for serde_json::Value {
    type Null = crate::path::NotNull;
    fn into_expr(self) -> crate::expr::Expr {
        crate::expr::Expr::Lit(Value::Json(self))
    }
}
