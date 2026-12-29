//! The schemas of plain values: numbers, text, dates, UUIDs, zeste's column
//! types (files, uploads, vectors, full-text vectors, decimals), the
//! geometries and GeoJSON features; the map keys written as text.
//!
//! Each is a constant JSON object (`plain!`): a value's schema does not
//! depend on the document.

use serde_json::{Value, json};

use super::{Components, JsonKey, JsonSchema, ObjectSchema, nullable};

macro_rules! plain {
    ($schema:tt: $($ty:ty),+) => {
        $(impl JsonSchema for $ty {
            fn schema(_: &mut Components) -> Value {
                json!($schema)
            }
        })+
    };
}

plain!({ "type": "integer" }: i8, u8, i16, i32, i64, i128, isize, u16, u32, u64, u128, usize);

plain!({ "type": "number" }: f32, f64);

plain!({ "type": "boolean" }: bool);

plain!({ "type": "string" }: String, str);

plain!({ "type": "string", "minLength": 1, "maxLength": 1 }: char);

plain!({ "type": "null" }: ());

/// serde sends a `PhantomData` as `null`.
impl<T: ?Sized> JsonSchema for std::marker::PhantomData<T> {
    fn schema(_: &mut Components) -> Value {
        json!({ "type": "null" })
    }
}

plain!({ "type": "string", "format": "date" }: jiff::civil::Date);

plain!({ "type": "string", "format": "uuid" }: zeste_query::uuid::Uuid);

plain!({ "type": "string", "format": "date-time" }: jiff::Timestamp);

plain!({ "type": "string", "description": "a date and time, of no time zone" }: jiff::civil::DateTime);

plain!({ "type": "string", "format": "time" }: jiff::civil::Time);

plain!({
    "type": "string",
    "format": "duration",
    "description": "a duration, ISO 8601 (`P1DT2H30M`); Django's `1 02:30:00` is read too",
    "example": "PT2M30S"
}: zeste_query::Interval);

plain!({ "type": "string", "description": "an IP address" }: zeste_db::types::Inet);

#[cfg(feature = "i18n")]
plain!({
    "type": "string",
    "enum": ["auto", "fuzzy", "reviewed", "stale"],
    "description": "a translation's status: made by a machine, doubtful, reviewed, or stale (its master changed since)"
}: zeste_query::i18n::Status);

plain!({ "type": "string", "format": "byte", "description": "bytes, in base64" }: zeste_query::Bytes);

plain!({ "type": "string", "description": "a value of an enumerated type" }: zeste_db::types::EnumValue);

plain!({ "type": "array", "items": { "type": "number" } }: zeste_db::types::Vector);

plain!({ "type": "array", "items": { "type": "number" } }: zeste_db::types::HalfVec);

plain!({
    "type": ["object", "null"],
    "description": "a stored file; null without one",
    "properties": {
        "url": { "type": ["string", "null"] },
        "name": { "type": "string" },
        "size": { "type": ["integer", "null"] }
    },
    "required": ["url", "name", "size"]
}: zeste_db::types::File);

plain!({
    "type": "object",
    "description": "a file: a part of a multipart form, or in JSON its name, its type and its content in base64",
    "properties": {
        "name": { "type": "string" },
        "type": { "type": "string" },
        "content": { "type": "string", "contentEncoding": "base64" }
    },
    "required": ["name", "content"]
}: crate::files::Upload);

plain!({ "type": "array", "items": {
    "type": "object",
    "properties": {
        "word": { "type": "string" },
        "positions": { "type": "array", "items": { "type": "integer" } }
    },
    "required": ["word", "positions"]
} }: zeste_db::types::TsVector);

plain!({
    "type": "object",
    "properties": { "lng": { "type": "number" }, "lat": { "type": "number" } },
    "required": ["lng", "lat"]
}: zeste_db::geo::Point);

plain!({ "type": "string", "description": "a PostGIS value, its EWKB in hexadecimal" }: zeste_db::geo::Shape);

plain!({
    "type": "object",
    "description": "a GeoJSON geometry",
    "properties": {
        "type": { "type": "string", "enum": ["Point", "LineString", "Polygon", "MultiPoint", "MultiLineString", "MultiPolygon", "GeometryCollection"] },
        "coordinates": { "type": "array" },
        "geometries": { "type": "array" }
    },
    "required": ["type"]
}: zeste_db::geo::Geometry);

plain!({
    "type": "object",
    "description": "a GeoJSON polygon",
    "properties": { "type": { "const": "Polygon" }, "coordinates": { "type": "array" } },
    "required": ["type", "coordinates"]
}: zeste_db::geo::Polygon);

plain!({
    "type": "object",
    "description": "a GeoJSON multipolygon",
    "properties": { "type": { "const": "MultiPolygon" }, "coordinates": { "type": "array" } },
    "required": ["type", "coordinates"]
}: zeste_db::geo::MultiPolygon);

#[cfg(feature = "decimal")]
plain!({ "type": "string", "format": "decimal" }: zeste_db::types::Decimal);

impl JsonSchema for zeste_db::geo::Feature {
    fn schema(components: &mut Components) -> Value {
        let geometry = zeste_db::geo::Geometry::schema(components);
        components.named("Feature", |_| {
            json!({
                "type": "object",
                "description": "a GeoJSON feature: its key, its geometry, and properties of its own",
                "properties": {
                    "id": { "type": ["integer", "string"] },
                    "type": { "const": "Feature" },
                    "geometry": nullable(geometry),
                    "properties": { "type": "object", "additionalProperties": true }
                },
                "required": ["type", "geometry", "properties"]
            })
        })
    }
}

impl JsonSchema for zeste_db::geo::FeatureCollection {
    fn schema(components: &mut Components) -> Value {
        let feature = zeste_db::geo::Feature::schema(components);
        components.named("FeatureCollection", |_| {
            json!({
                "type": "object",
                "description": "a GeoJSON feature collection: a map's layer",
                "properties": {
                    "type": { "const": "FeatureCollection" },
                    "features": { "type": "array", "items": feature }
                },
                "required": ["type", "features"]
            })
        })
    }
}

impl ObjectSchema for zeste_db::geo::Feature {}

impl ObjectSchema for zeste_db::geo::FeatureCollection {}

impl ObjectSchema for zeste_db::geo::Point {}

impl JsonKey for String {}

impl JsonKey for str {}

impl<T: JsonKey + ?Sized> JsonKey for &T {
    fn names() -> Option<Value> {
        T::names()
    }
}

macro_rules! integer_keys {
    ($($ty:ty),+) => {
        $(impl JsonKey for $ty {
            fn names() -> Option<Value> {
                Some(json!({ "pattern": "^-?[0-9]+$" }))
            }
        })+
    };
}

integer_keys!(
    i8, u8, i16, i32, i64, i128, isize, u16, u32, u64, u128, usize
);

impl JsonKey for zeste_query::uuid::Uuid {}

impl JsonKey for jiff::civil::Date {}
