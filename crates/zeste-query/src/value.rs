//! Literal values bound as parameters.

/// A query parameter. The driver (zeste-db) converts it to its own types.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// SQL's NULL.
    Null,
    /// A boolean.
    Bool(bool),
    /// An integer (every width).
    Int(i64),
    /// A float.
    Float(f64),
    /// A text.
    Text(String),
    /// An array of integers (`bigint[]`): one parameter for a long `IN`.
    IntArray(Vec<i64>),
    /// An array of texts (`text[]`).
    TextArray(Vec<String>),
    /// A calendar date.
    Date(jiff::civil::Date),
    /// A moment (`timestamp with time zone`).
    Timestamp(jiff::Timestamp),
    /// A time of day (`time without time zone`).
    Time(jiff::civil::Time),
    /// A length of time (`interval`).
    Interval(crate::interval::Interval),
    /// A date and time of no time zone (`timestamp without time zone`).
    LocalTimestamp(jiff::civil::DateTime),
    /// A JSON value (`jsonb`, `json`).
    Json(serde_json::Value),
    /// A value already in the engine's binary form, for the type of the
    /// column it goes to: the bytes of a `bytea`, the EWKB of a PostGIS
    /// value, the binary form of a `vector`, a `tsvector`, an enum.
    Binary(Vec<u8>),
    /// An array of values, each written as the array's element type.
    Array(Vec<Value>),
    /// A `uuid`.
    Uuid(uuid::Uuid),
    /// A `numeric`.
    #[cfg(feature = "decimal")]
    Decimal(rust_decimal::Decimal),
}

/// A type a column can have that is written as a [`Value`]: what makes it
/// an operand of its own paths, so that inputs and updates can write it.
/// The types of `Value`'s own variants (integers, texts, dates) are
/// operands already; this is for the others, here and in the engine's
/// crate (`zeste::db::types`).
pub trait ToValue {
    /// The value, to be sent as a parameter.
    fn to_value(self) -> Value;
}

impl ToValue for serde_json::Value {
    fn to_value(self) -> Value {
        Value::Json(self)
    }
}

impl ToValue for jiff::civil::DateTime {
    fn to_value(self) -> Value {
        Value::LocalTimestamp(self)
    }
}

/// A `bytea`.
impl ToValue for Vec<u8> {
    fn to_value(self) -> Value {
        Value::Binary(self)
    }
}

/// An array of a type written as a value.
impl<T: ToValue> ToValue for Vec<T> {
    fn to_value(self) -> Value {
        Value::Array(self.into_iter().map(ToValue::to_value).collect())
    }
}

#[cfg(feature = "decimal")]
impl ToValue for rust_decimal::Decimal {
    fn to_value(self) -> Value {
        Value::Decimal(self)
    }
}

impl From<jiff::civil::Date> for Value {
    fn from(v: jiff::civil::Date) -> Self {
        Value::Date(v)
    }
}
impl From<jiff::Timestamp> for Value {
    fn from(v: jiff::Timestamp) -> Self {
        Value::Timestamp(v)
    }
}

impl From<jiff::civil::Time> for Value {
    fn from(v: jiff::civil::Time) -> Self {
        Value::Time(v)
    }
}
impl From<jiff::civil::DateTime> for Value {
    fn from(v: jiff::civil::DateTime) -> Self {
        Value::LocalTimestamp(v)
    }
}
impl From<crate::interval::Interval> for Value {
    fn from(v: crate::interval::Interval) -> Self {
        Value::Interval(v)
    }
}

impl From<bool> for Value {
    fn from(v: bool) -> Self {
        Value::Bool(v)
    }
}
impl From<i64> for Value {
    fn from(v: i64) -> Self {
        Value::Int(v)
    }
}
impl From<i32> for Value {
    fn from(v: i32) -> Self {
        Value::Int(v.into())
    }
}
impl From<f64> for Value {
    fn from(v: f64) -> Self {
        Value::Float(v)
    }
}
impl From<String> for Value {
    fn from(v: String) -> Self {
        Value::Text(v)
    }
}
impl From<&str> for Value {
    fn from(v: &str) -> Self {
        Value::Text(v.to_owned())
    }
}
