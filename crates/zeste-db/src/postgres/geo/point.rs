//! [`Point`]: a `geography(Point, 4326)` or `geometry(Point, …)` column,
//! read from PostGIS's EWKB by `parse_point`, written back with the SRID
//! 4326, and read from `{"lng": …, "lat": …}` in an input.

use std::error::Error;

use serde::{Deserialize, Serialize};
use tokio_postgres::types::{FromSql, Type};
use zeste_query::geo::{GeoPoint, Geographic};
use zeste_query::{ToValue, Value};

use super::Geometry;
use super::ewkb::{HAS_SRID, WKB_POINT};

/// A geographic point, in degrees. Written with the SRID 4326 (WGS 84),
/// the one of a `geography`. Read from `{"lng": …, "lat": …}`, a longitude
/// in [-180, 180] and a latitude in [-90, 90].
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Point {
    /// Longitude, in degrees (-180 to 180).
    pub lng: f64,
    /// Latitude, in degrees (-90 to 90).
    pub lat: f64,
}

impl<'de> Deserialize<'de> for Point {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Sent {
            lng: f64,
            lat: f64,
        }
        let Sent { lng, lat } = Sent::deserialize(deserializer)?;
        Geometry::Point([lng, lat])
            .check()
            .map_err(|m| serde::de::Error::custom(format!("{}{m}", zeste_query::FOR_THE_CLIENT)))?;
        Ok(Point { lng, lat })
    }
}

impl GeoPoint for Point {}

impl Geographic for Point {}

impl ToValue for Point {
    fn to_value(self) -> Value {
        // EWKB, little endian: a point with an SRID.
        let mut out = vec![1];
        out.extend_from_slice(&(WKB_POINT | HAS_SRID).to_le_bytes());
        out.extend_from_slice(&4326u32.to_le_bytes());
        out.extend_from_slice(&self.lng.to_le_bytes());
        out.extend_from_slice(&self.lat.to_le_bytes());
        Value::Binary(out)
    }
}

pub(super) fn parse_point(raw: &[u8]) -> Result<Point, String> {
    let (&order, rest) = raw.split_first().ok_or("empty geometry")?;
    let little = match order {
        0 => false,
        1 => true,
        other => return Err(format!("unknown byte order {other}")),
    };
    let u32_at = |at: usize| -> Result<u32, String> {
        let bytes: [u8; 4] = rest
            .get(at..at + 4)
            .and_then(|b| b.try_into().ok())
            .ok_or("truncated geometry")?;
        Ok(if little {
            u32::from_le_bytes(bytes)
        } else {
            u32::from_be_bytes(bytes)
        })
    };
    let f64_at = |at: usize| -> Result<f64, String> {
        let bytes: [u8; 8] = rest
            .get(at..at + 8)
            .and_then(|b| b.try_into().ok())
            .ok_or("truncated geometry")?;
        Ok(if little {
            f64::from_le_bytes(bytes)
        } else {
            f64::from_be_bytes(bytes)
        })
    };
    let kind = u32_at(0)?;
    if kind & 0xff != WKB_POINT {
        return Err(format!("not a point (WKB type {})", kind & 0xff));
    }
    let coordinates = if kind & HAS_SRID != 0 { 8 } else { 4 };
    Ok(Point {
        lng: f64_at(coordinates)?,
        lat: f64_at(coordinates + 8)?,
    })
}

impl<'a> FromSql<'a> for Point {
    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, Box<dyn Error + Sync + Send>> {
        Ok(parse_point(raw)?)
    }

    fn accepts(ty: &Type) -> bool {
        matches!(ty.name(), "geography" | "geometry")
    }
}
