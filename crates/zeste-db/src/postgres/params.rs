//! Conversion of `Value` to PostgreSQL's binary format.
//!
//! PostgreSQL infers the type of each parameter from its context (the column
//! it is compared to). A `Value::Int` is therefore written in the width the
//! server expects: the same query works on a `smallint`, `integer` or
//! `bigint` column.

use std::error::Error;

use bytes::BytesMut;
use tokio_postgres::types::{IsNull, Kind, ToSql, Type, to_sql_checked};
use zeste_query::Value;

#[derive(Debug)]
pub(crate) struct Param<'a>(pub &'a Value);

type Boxed = Box<dyn Error + Sync + Send>;

impl ToSql for Param<'_> {
    fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> Result<IsNull, Boxed> {
        match self.0 {
            Value::Null => Ok(IsNull::Yes),
            Value::Bool(b) => b.to_sql_checked(ty, out),
            Value::Int(i) => match *ty {
                Type::INT2 => i16::try_from(*i)?.to_sql_checked(ty, out),
                Type::INT4 => i32::try_from(*i)?.to_sql_checked(ty, out),
                Type::FLOAT8 => (*i as f64).to_sql_checked(ty, out),
                _ => i.to_sql_checked(ty, out),
            },
            Value::Float(f) => match *ty {
                Type::FLOAT4 => (*f as f32).to_sql_checked(ty, out),
                _ => f.to_sql_checked(ty, out),
            },
            // A label of an enumerated type: its binary form is the text.
            Value::Text(s) if matches!(ty.kind(), Kind::Enum(_)) => {
                out.extend_from_slice(s.as_bytes());
                Ok(IsNull::No)
            }
            Value::Text(s) => s.to_sql_checked(ty, out),
            Value::IntArray(v) => match *ty {
                Type::INT2_ARRAY => v
                    .iter()
                    .map(|i| i16::try_from(*i))
                    .collect::<Result<Vec<_>, _>>()?
                    .to_sql_checked(ty, out),
                Type::INT4_ARRAY => v
                    .iter()
                    .map(|i| i32::try_from(*i))
                    .collect::<Result<Vec<_>, _>>()?
                    .to_sql_checked(ty, out),
                _ => v.to_sql_checked(ty, out),
            },
            // An array of an enumerated type: each label as above.
            Value::TextArray(v) if matches!(ty.kind(), Kind::Array(item) if matches!(item.kind(), Kind::Enum(_))) =>
            {
                let labels: Vec<Value> = v.iter().map(|s| Value::Text(s.clone())).collect();
                labels.iter().map(Param).collect::<Vec<_>>().to_sql(ty, out)
            }
            Value::TextArray(v) => v.to_sql_checked(ty, out),
            Value::Date(d) => d.to_sql_checked(ty, out),
            Value::Timestamp(t) => t.to_sql_checked(ty, out),
            Value::LocalTimestamp(t) => t.to_sql_checked(ty, out),
            Value::Time(t) => t.to_sql_checked(ty, out),
            Value::Interval(i) => i.to_sql_checked(ty, out),
            Value::Json(j) => j.to_sql_checked(ty, out),
            // Its 16 bytes, PostgreSQL's binary form of a `uuid`; compared
            // with a text, its text.
            Value::Uuid(u) => match *ty {
                Type::TEXT | Type::VARCHAR => u.to_string().to_sql_checked(ty, out),
                _ => {
                    out.extend_from_slice(u.as_bytes());
                    Ok(IsNull::No)
                }
            },
            // Already in the binary form of the column's type.
            Value::Binary(bytes) => {
                out.extend_from_slice(bytes);
                Ok(IsNull::No)
            }
            Value::Array(items) => match ty.kind() {
                Kind::Array(_) => items.iter().map(Param).collect::<Vec<_>>().to_sql(ty, out),
                _ => Err(format!("an array given for a column of type {ty}").into()),
            },
            #[cfg(feature = "decimal")]
            Value::Decimal(d) => d.to_sql_checked(ty, out),
        }
    }

    fn accepts(_: &Type) -> bool {
        // Type checking is done value by value in `to_sql`.
        true
    }

    to_sql_checked!();
}
