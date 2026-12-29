//! GeoJSON's [`Feature`] and [`FeatureCollection`]: what a map draws, as
//! `rest_framework_gis` writes them.

use serde::Serialize;

use super::Geometry;

/// A GeoJSON feature: what a map draws of one object. As
/// `rest_framework_gis` writes one: its `id` beside `type`, its geometry
/// (`null` without one), its other values in `properties`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Feature {
    /// The object's key: GeoJSON's `id`, a number or a string (RFC 7946
    /// allows both: a UUID key is a string).
    pub id: Option<serde_json::Value>,
    /// Where it is; `None` (`null`) without one.
    pub geometry: Option<Geometry>,
    /// Its other values.
    pub properties: serde_json::Map<String, serde_json::Value>,
}

impl Feature {
    /// The feature of the object `id` at `geometry`.
    pub fn new(id: impl zeste_query::Key, geometry: Option<impl Into<Geometry>>) -> Feature {
        Feature {
            id: Some(id.to_json()),
            geometry: geometry.map(Into::into),
            properties: serde_json::Map::new(),
        }
    }

    /// The same with a property.
    pub fn with(mut self, name: &str, value: impl Serialize) -> Feature {
        let value = serde_json::to_value(value).unwrap_or(serde_json::Value::Null);
        self.properties.insert(name.to_owned(), value);
        self
    }
}

impl Serialize for Feature {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(None)?;
        if let Some(id) = &self.id {
            map.serialize_entry("id", id)?;
        }
        map.serialize_entry("type", "Feature")?;
        map.serialize_entry("geometry", &self.geometry)?;
        map.serialize_entry("properties", &self.properties)?;
        map.end()
    }
}

/// A GeoJSON `FeatureCollection`: a map's layer.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FeatureCollection {
    /// The layer's features, in order.
    pub features: Vec<Feature>,
}

impl FeatureCollection {
    /// A layer of these features.
    pub fn new(features: Vec<Feature>) -> FeatureCollection {
        FeatureCollection { features }
    }

    /// This layer, then `other`'s features: two layers in one answer.
    pub fn chain(mut self, other: FeatureCollection) -> FeatureCollection {
        self.features.extend(other.features);
        self
    }
}

impl Serialize for FeatureCollection {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(Some(2))?;
        map.serialize_entry("type", "FeatureCollection")?;
        map.serialize_entry("features", &self.features)?;
        map.end()
    }
}
