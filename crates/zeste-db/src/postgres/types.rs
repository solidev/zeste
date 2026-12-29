//! Column types beyond those of the standard library, `jiff` and
//! `serde_json`: each reads and writes its PostgreSQL type exactly, in the
//! binary format the server sends.
//!
//! | PostgreSQL | Rust |
//! | --- | --- |
//! | `numeric(p, s)` | [`Decimal`] (feature `decimal`) |
//! | `bytea` | [`Bytes`] |
//! | `uuid` | [`Uuid`] |
//! | `jsonb`, `json` | [`Json<T>`](Json), `Json` for any JSON |
//! | `inet` | [`Inet`] |
//! | `interval` | [`Interval`] |
//! | `geography(…)`, `geometry(…)` | [`Point`](super::geo::Point) for a point, [`Shape`](super::geo::Shape) for any |
//! | `vector(n)`, `vector` (pgvector) | [`Vector`] |
//! | `halfvec(n)`, `halfvec` (pgvector) | [`HalfVec`] |
//! | `tsvector` | [`TsVector`] |
//! | an enumerated type | [`EnumValue`] |
//!
//! Each has a `Default`, as a model's columns need one
//! ([`FromPartialRow`](super::FromPartialRow)); each is written as a
//! [`ToValue`] (an input sets it, an update changes it), and goes to and
//! from JSON: an address as text, a vector as numbers, a decimal as text,
//! an enum's value as its label.

/// An `interval` column: a length of time, ISO 8601 on the wire.
pub use zeste_query::Interval;

/// A `bytea` column: its bytes, base64 in JSON.
pub use zeste_query::Bytes;

/// A `uuid` column, or a key that is one.
pub use zeste_query::uuid::Uuid;

/// A `jsonb` column: `Json<T>`, a `T` read and written by serde; `Json`
/// alone, any JSON.
pub use zeste_query::Json;

use std::error::Error;
use std::net::{IpAddr, Ipv4Addr};

use bytes::{BufMut, BytesMut};
use serde::{Deserialize, Serialize};
use tokio_postgres::types::{FromSql, IsNull, Kind, ToSql, Type, to_sql_checked};
use zeste_query::{ToValue, Value};

#[cfg(feature = "decimal")]
pub use rust_decimal::Decimal;

/// A stored file: see [`files`](super::files).
pub use super::files::{Described, File};

type Boxed = Box<dyn Error + Sync + Send>;

mod vector;
pub use vector::{HalfVec, Vector};

/// The binary form of a value, as its `ToSql` writes it for `ty`.
#[allow(
    clippy::unreachable,
    reason = "the types this is called with write any value they hold"
)]
fn binary<T: ToSql>(value: &T, ty: &Type) -> Value {
    let mut out = BytesMut::new();
    match value.to_sql(ty, &mut out) {
        Ok(IsNull::No) => Value::Binary(out.to_vec()),
        Ok(IsNull::Yes) => Value::Null,
        // Every type here writes any value it holds.
        Err(error) => unreachable!("a value that cannot be written: {error}"),
    }
}

/// An `inet` value: an address, read and written as PostgreSQL holds it.
/// (A network mask other than the full one is refused when it is read.)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Inet(pub IpAddr);

impl ToValue for Inet {
    fn to_value(self) -> Value {
        binary(&self.0, &Type::INET)
    }
}

impl Default for Inet {
    fn default() -> Self {
        Inet(IpAddr::V4(Ipv4Addr::UNSPECIFIED))
    }
}

impl<'a> FromSql<'a> for Inet {
    fn from_sql(ty: &Type, raw: &'a [u8]) -> Result<Self, Boxed> {
        Ok(Inet(IpAddr::from_sql(ty, raw)?))
    }

    fn accepts(ty: &Type) -> bool {
        <IpAddr as FromSql>::accepts(ty)
    }
}

impl ToSql for Inet {
    fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> Result<IsNull, Boxed> {
        self.0.to_sql(ty, out)
    }

    fn accepts(ty: &Type) -> bool {
        <IpAddr as ToSql>::accepts(ty)
    }

    to_sql_checked!();
}

/// A word of a [`TsVector`], with its positions in the text. Each position
/// keeps PostgreSQL's two bits of weight above its 14 bits of position.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lexeme {
    /// The word, as the text search configuration made it.
    pub word: String,
    /// Its positions in the text, each with its weight.
    pub positions: Vec<u16>,
}

/// A `tsvector`: its words, in PostgreSQL's order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TsVector(pub Vec<Lexeme>);

impl zeste_query::text_search::TsVectorType for TsVector {}

impl ToValue for TsVector {
    fn to_value(self) -> Value {
        binary(&self, &Type::TS_VECTOR)
    }
}

impl<'a> FromSql<'a> for TsVector {
    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, Boxed> {
        let mut at = 0;
        let mut take = |n: usize| -> Result<&'a [u8], Boxed> {
            let out = raw.get(at..at + n).ok_or("truncated tsvector")?;
            at += n;
            Ok(out)
        };
        let count = i32::from_be_bytes(take(4)?.try_into()?);
        // No more room than the value could hold: the count is read from it.
        let mut lexemes = Vec::with_capacity(usize::try_from(count)?.min(raw.len()));
        for _ in 0..count {
            let rest = raw.get(at..).ok_or("truncated tsvector")?;
            let end = rest
                .iter()
                .position(|b| *b == 0)
                .ok_or("truncated tsvector")?;
            let word = std::str::from_utf8(&rest[..end])?.to_owned();
            at += end + 1;
            let mut take = |n: usize| -> Result<&'a [u8], Boxed> {
                let out = raw.get(at..at + n).ok_or("truncated tsvector")?;
                at += n;
                Ok(out)
            };
            let positions = u16::from_be_bytes(take(2)?.try_into()?);
            let positions = (0..positions)
                .map(|_| Ok(u16::from_be_bytes(take(2)?.try_into()?)))
                .collect::<Result<Vec<u16>, Boxed>>()?;
            lexemes.push(Lexeme { word, positions });
        }
        Ok(TsVector(lexemes))
    }

    fn accepts(ty: &Type) -> bool {
        ty.name() == "tsvector"
    }
}

impl ToSql for TsVector {
    fn to_sql(&self, _: &Type, out: &mut BytesMut) -> Result<IsNull, Boxed> {
        out.put_i32(i32::try_from(self.0.len())?);
        for lexeme in &self.0 {
            out.put_slice(lexeme.word.as_bytes());
            out.put_u8(0);
            out.put_u16(u16::try_from(lexeme.positions.len())?);
            for position in &lexeme.positions {
                out.put_u16(*position);
            }
        }
        Ok(IsNull::No)
    }

    fn accepts(ty: &Type) -> bool {
        ty.name() == "tsvector"
    }

    to_sql_checked!();
}

/// A value of an enumerated type (`CREATE TYPE … AS ENUM`), by its label.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EnumValue(pub String);

impl ToValue for EnumValue {
    fn to_value(self) -> Value {
        // An enum's binary form is its label.
        Value::Binary(self.0.into_bytes())
    }
}

impl<'a> FromSql<'a> for EnumValue {
    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, Boxed> {
        Ok(EnumValue(std::str::from_utf8(raw)?.to_owned()))
    }

    fn accepts(ty: &Type) -> bool {
        matches!(ty.kind(), Kind::Enum(_))
    }
}

impl ToSql for EnumValue {
    fn to_sql(&self, _: &Type, out: &mut BytesMut) -> Result<IsNull, Boxed> {
        out.put_slice(self.0.as_bytes());
        Ok(IsNull::No)
    }

    fn accepts(ty: &Type) -> bool {
        matches!(ty.kind(), Kind::Enum(_))
    }

    to_sql_checked!();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip<T>(value: &T, ty: &Type) -> T
    where
        T: ToSql + for<'a> FromSql<'a>,
    {
        let mut out = BytesMut::new();
        value.to_sql(ty, &mut out).unwrap();
        T::from_sql(ty, &out).unwrap()
    }

    #[test]
    fn vectors_and_text_vectors_round_trip() {
        let ty = Type::new("vector".into(), 0, Kind::Simple, "public".into());
        let vector = Vector(vec![1.0, -0.5, 3.25]);
        assert_eq!(round_trip(&vector, &ty), vector);
        let ty = Type::TS_VECTOR;
        let text = TsVector(vec![
            Lexeme {
                word: "gare".into(),
                positions: vec![1, 0x4003],
            },
            Lexeme {
                word: "quai".into(),
                positions: vec![],
            },
        ]);
        assert_eq!(round_trip(&text, &ty), text);
    }

    #[test]
    fn truncated_values_are_refused() {
        let ty = Type::new("vector".into(), 0, Kind::Simple, "public".into());
        assert!(Vector::from_sql(&ty, &[0, 2, 0, 0, 0, 0, 0, 0]).is_err());
        assert!(TsVector::from_sql(&Type::TS_VECTOR, &[0, 0, 0, 1, b'a']).is_err());
    }
}
