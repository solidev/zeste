//! [`SqlType`]: the SQL name of a column's Rust type, what a cast is
//! written with (`.cast::<f64>()`: `CAST(x AS double precision)`,
//! `func::value::<i32>(5)`: `CAST($1 AS integer)`).
//!
//! The scalar types are here; a typed key's is its raw key's (zeste-db,
//! `Id`), an enum of choices' is `text` (the derive emits it).

/// A Rust type of a column, and the SQL type it is held as: what a cast to
/// it writes.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no SQL type a cast can name",
    label = "not a column type zeste casts to",
    note = "a cast goes to a number, a text, a boolean, a date or a moment, a uuid, a decimal, JSON, a typed key or an enum of choices; for another type, `.wrap::<U>(\"CAST({{}} AS …)\")`"
)]
pub trait SqlType {
    /// The SQL type, as a cast names it (`double precision`).
    const SQL: &'static str;
}

macro_rules! sql_types {
    ($($rust:ty => $sql:literal),* $(,)?) => {$(
        impl SqlType for $rust {
            const SQL: &'static str = $sql;
        }
    )*};
}

sql_types!(
    i16 => "smallint",
    i32 => "integer",
    i64 => "bigint",
    f32 => "real",
    f64 => "double precision",
    String => "text",
    bool => "boolean",
    jiff::civil::Date => "date",
    jiff::civil::Time => "time",
    jiff::civil::DateTime => "timestamp",
    jiff::Timestamp => "timestamp with time zone",
    uuid::Uuid => "uuid",
    serde_json::Value => "jsonb",
);

#[cfg(feature = "decimal")]
sql_types!(rust_decimal::Decimal => "numeric");
