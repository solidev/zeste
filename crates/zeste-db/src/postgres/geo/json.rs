//! GeoJSON: a [`Geometry`] in an answer (`{"type": …, "coordinates": …}`)
//! and read back from an input, its positions checked.

use serde::{Deserialize, Serialize};

use super::{Geometry, Position};

impl Serialize for Geometry {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(Some(2))?;
        map.serialize_entry("type", self.kind())?;
        match self {
            Geometry::Point(p) => map.serialize_entry("coordinates", p)?,
            Geometry::LineString(c) | Geometry::MultiPoint(c) => {
                map.serialize_entry("coordinates", c)?
            }
            Geometry::Polygon(c) | Geometry::MultiLineString(c) => {
                map.serialize_entry("coordinates", c)?
            }
            Geometry::MultiPolygon(c) => map.serialize_entry("coordinates", c)?,
            Geometry::GeometryCollection(g) => map.serialize_entry("geometries", g)?,
        }
        map.end()
    }
}

#[derive(Deserialize)]
struct GeoJson {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    coordinates: Option<serde_json::Value>,
    #[serde(default)]
    geometries: Option<Vec<serde_json::Value>>,
}

/// A GeoJSON position: two numbers, or three (an altitude, dropped).
fn position(value: &serde_json::Value) -> Result<Position, String> {
    let bad = || format!("not a position: {value}");
    let items = value.as_array().ok_or_else(bad)?;
    if !(2..=4).contains(&items.len()) {
        return Err(bad());
    }
    let number = |i: usize| items[i].as_f64().ok_or_else(bad);
    Ok([number(0)?, number(1)?])
}

fn list<T>(
    value: &serde_json::Value,
    item: fn(&serde_json::Value) -> Result<T, String>,
) -> Result<Vec<T>, String> {
    value
        .as_array()
        .ok_or_else(|| format!("not a list: {value}"))?
        .iter()
        .map(item)
        .collect()
}

fn positions(value: &serde_json::Value) -> Result<Vec<Position>, String> {
    list(value, position)
}

fn rings(value: &serde_json::Value) -> Result<Vec<Vec<Position>>, String> {
    list(value, positions)
}

impl<'de> Deserialize<'de> for Geometry {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error as _;
        let json = GeoJson::deserialize(deserializer)?;
        let coordinates = || {
            json.coordinates
                .clone()
                .ok_or_else(|| D::Error::custom("a GeoJSON geometry has coordinates"))
        };
        let e = D::Error::custom;
        let geometry = match json.kind.as_str() {
            "Point" => Geometry::Point(position(&coordinates()?).map_err(e)?),
            "LineString" => Geometry::LineString(positions(&coordinates()?).map_err(e)?),
            "Polygon" => Geometry::Polygon(rings(&coordinates()?).map_err(e)?),
            "MultiPoint" => Geometry::MultiPoint(positions(&coordinates()?).map_err(e)?),
            "MultiLineString" => Geometry::MultiLineString(rings(&coordinates()?).map_err(e)?),
            "MultiPolygon" => Geometry::MultiPolygon(list(&coordinates()?, rings).map_err(e)?),
            "GeometryCollection" => Geometry::GeometryCollection(
                json.geometries
                    .clone()
                    .ok_or_else(|| D::Error::custom("a collection has geometries"))?
                    .into_iter()
                    .map(|g| serde_json::from_value(g).map_err(D::Error::custom))
                    .collect::<Result<_, _>>()?,
            ),
            other => {
                return Err(D::Error::custom(format!(
                    "{}not a GeoJSON geometry: {other}",
                    zeste_query::FOR_THE_CLIENT
                )));
            }
        };
        geometry
            .check()
            .map_err(|m| D::Error::custom(format!("{}{m}", zeste_query::FOR_THE_CLIENT)))?;
        Ok(geometry)
    }
}
