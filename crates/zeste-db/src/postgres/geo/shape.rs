//! [`Shape`]: any geometry kept as the EWKB PostGIS sent, written back the
//! same, so that nothing is lost; its GeoJSON is the [`Geometry`] it reads
//! as.

use std::error::Error;

use bytes::{BufMut, BytesMut};
use serde::{Deserialize, Serialize};
use tokio_postgres::types::{FromSql, IsNull, ToSql, Type, to_sql_checked};
use zeste_query::{ToValue, Value};

/// A PostGIS value of any shape, as its EWKB: what the database holds,
/// byte for byte. In JSON, the EWKB in hexadecimal, as PostGIS writes it
/// as text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shape {
    /// The bytes PostGIS sent.
    pub ewkb: Vec<u8>,
}

impl ToValue for Shape {
    fn to_value(self) -> Value {
        Value::Binary(self.ewkb)
    }
}

impl Serialize for Shape {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let hex: String = self.ewkb.iter().map(|b| format!("{b:02X}")).collect();
        serializer.serialize_str(&hex)
    }
}

impl<'de> Deserialize<'de> for Shape {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let hex = String::deserialize(deserializer)?;
        if hex.len() % 2 != 0 {
            return Err(serde::de::Error::custom("an EWKB in hexadecimal"));
        }
        let ewkb = (0..hex.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(hex.get(at..at + 2).unwrap_or("x"), 16))
            .collect::<Result<Vec<u8>, _>>()
            .map_err(|_| serde::de::Error::custom("an EWKB in hexadecimal"))?;
        Ok(Shape { ewkb })
    }
}

impl<'a> FromSql<'a> for Shape {
    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, Box<dyn Error + Sync + Send>> {
        Ok(Shape { ewkb: raw.to_vec() })
    }

    fn accepts(ty: &Type) -> bool {
        matches!(ty.name(), "geography" | "geometry")
    }
}

impl ToSql for Shape {
    fn to_sql(&self, _: &Type, out: &mut BytesMut) -> Result<IsNull, Box<dyn Error + Sync + Send>> {
        out.put_slice(&self.ewkb);
        Ok(IsNull::No)
    }

    fn accepts(ty: &Type) -> bool {
        matches!(ty.name(), "geography" | "geometry")
    }

    to_sql_checked!();
}
