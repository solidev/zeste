//! PostGIS values.
//!
//! A `geography(Point, 4326)` or `geometry(Point, …)` column is read as a
//! [`Point`]. PostGIS sends both as EWKB: a byte-order flag, a type word that
//! may announce an SRID, the SRID, then the coordinates.
//!
//! Shapes are [`Polygon`], [`MultiPolygon`], or any [`Geometry`] (points,
//! lines, polygons, their multiples, collections): read and written as
//! EWKB, with the SRID 4326 when written, and as GeoJSON in an answer and
//! in an input. A third and fourth coordinate (Z, M) are read and dropped.
//!
//! [`Shape`] keeps a value's EWKB as PostGIS sends it, written back the
//! same, for what must not lose a byte.
//!
//! [`Geometry`] and the column types made of it are here; the rest is by
//! form: `point.rs` ([`Point`]), `shape.rs` ([`Shape`]), `ewkb.rs` (the
//! binary form, read and written), `json.rs` (GeoJSON in and out),
//! `feature.rs` ([`Feature`], [`FeatureCollection`]), `widen.rs`
//! ([`GeometryExt`]: a geography read as any geometry).

mod ewkb;
mod feature;
mod json;
mod point;
mod shape;
#[cfg(test)]
mod tests;
mod widen;

pub use feature::{Feature, FeatureCollection};
pub use point::Point;
pub use shape::Shape;
pub use widen::GeometryExt;
pub use zeste_query::geo::{BBox, GeoOperand};

use std::error::Error;

use serde::{Deserialize, Serialize};
use tokio_postgres::types::{FromSql, Type};
use zeste_query::geo::Geographic;
use zeste_query::{ToValue, Value};

// ---------------------------------------------------------------------------
// Any geometry.

/// A position: longitude, latitude (GeoJSON's order).
pub type Position = [f64; 2];

/// Any PostGIS geometry, in degrees: GeoJSON's geometries.
#[derive(Debug, Clone, PartialEq)]
pub enum Geometry {
    /// One position.
    Point(Position),
    /// A line through two positions or more.
    LineString(Vec<Position>),
    /// Rings, the first the outer one; each closed (its last position is
    /// its first).
    Polygon(Vec<Vec<Position>>),
    /// Several points.
    MultiPoint(Vec<Position>),
    /// Several lines.
    MultiLineString(Vec<Vec<Position>>),
    /// Several polygons, each its rings.
    MultiPolygon(Vec<Vec<Vec<Position>>>),
    /// Geometries of any kind, together.
    GeometryCollection(Vec<Geometry>),
}

/// A polygon column: its rings, the first the outer one.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Polygon(pub Vec<Vec<Position>>);

/// A multipolygon column.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MultiPolygon(pub Vec<Vec<Vec<Position>>>);

impl Geographic for Geometry {}
impl Geographic for Shape {}
impl Geographic for Polygon {}
impl Geographic for MultiPolygon {}

impl Geometry {
    fn kind(&self) -> &'static str {
        match self {
            Geometry::Point(_) => "Point",
            Geometry::LineString(_) => "LineString",
            Geometry::Polygon(_) => "Polygon",
            Geometry::MultiPoint(_) => "MultiPoint",
            Geometry::MultiLineString(_) => "MultiLineString",
            Geometry::MultiPolygon(_) => "MultiPolygon",
            Geometry::GeometryCollection(_) => "GeometryCollection",
        }
    }

    /// Is it what a database accepts: positions in range, lines of two
    /// positions or more, rings closed and of four or more.
    pub fn check(&self) -> Result<(), String> {
        let position = |p: &Position| {
            if !(-180.0..=180.0).contains(&p[0]) || !(-90.0..=90.0).contains(&p[1]) {
                return Err(format!(
                    "[{}, {}] is not a longitude and a latitude",
                    p[0], p[1]
                ));
            }
            Ok(())
        };
        let ring = |r: &Vec<Position>| -> Result<(), String> {
            r.iter().try_for_each(position)?;
            if r.len() < 4 || r.first() != r.last() {
                return Err("a ring has four positions or more, its last one its first".to_owned());
            }
            Ok(())
        };
        let polygon = |rings: &Vec<Vec<Position>>| -> Result<(), String> {
            if rings.is_empty() {
                return Err("a polygon has a ring".to_owned());
            }
            rings.iter().try_for_each(ring)
        };
        let line = |l: &Vec<Position>| -> Result<(), String> {
            l.iter().try_for_each(position)?;
            if l.len() < 2 {
                return Err("a line has two positions or more".to_owned());
            }
            Ok(())
        };
        match self {
            Geometry::Point(p) => position(p),
            Geometry::MultiPoint(ps) => ps.iter().try_for_each(position),
            Geometry::LineString(l) => line(l),
            Geometry::MultiLineString(ls) => ls.iter().try_for_each(line),
            Geometry::Polygon(p) => polygon(p),
            Geometry::MultiPolygon(ps) => ps.iter().try_for_each(polygon),
            Geometry::GeometryCollection(parts) => parts.iter().try_for_each(Geometry::check),
        }
    }
}

fn accepts_geo(ty: &Type) -> bool {
    matches!(ty.name(), "geography" | "geometry")
}

impl<'a> FromSql<'a> for Geometry {
    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, Box<dyn Error + Sync + Send>> {
        Ok(Geometry::from_ewkb(raw)?)
    }
    fn accepts(ty: &Type) -> bool {
        accepts_geo(ty)
    }
}

impl ToValue for Geometry {
    fn to_value(self) -> Value {
        Value::Binary(self.to_ewkb())
    }
}

macro_rules! shaped {
    ($name:ident, $variant:ident, $what:literal) => {
        impl From<$name> for Geometry {
            fn from(shape: $name) -> Geometry {
                Geometry::$variant(shape.0)
            }
        }

        impl TryFrom<Geometry> for $name {
            type Error = String;
            fn try_from(geometry: Geometry) -> Result<$name, String> {
                match geometry {
                    Geometry::$variant(inner) => Ok($name(inner)),
                    other => Err(format!(concat!("not a ", $what, ": a {}"), other.kind())),
                }
            }
        }

        impl<'a> FromSql<'a> for $name {
            fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, Box<dyn Error + Sync + Send>> {
                Ok($name::try_from(Geometry::from_ewkb(raw)?)?)
            }
            fn accepts(ty: &Type) -> bool {
                accepts_geo(ty)
            }
        }

        impl ToValue for $name {
            fn to_value(self) -> Value {
                Value::Binary(Geometry::from(self).to_ewkb())
            }
        }

        impl Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                Geometry::$variant(self.0.clone()).serialize(serializer)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                $name::try_from(Geometry::deserialize(deserializer)?).map_err(|m| {
                    serde::de::Error::custom(format!("{}{m}", zeste_query::FOR_THE_CLIENT))
                })
            }
        }
    };
}

shaped!(Polygon, Polygon, "polygon");
shaped!(MultiPolygon, MultiPolygon, "multipolygon");

impl From<Point> for Geometry {
    fn from(point: Point) -> Geometry {
        Geometry::Point([point.lng, point.lat])
    }
}
