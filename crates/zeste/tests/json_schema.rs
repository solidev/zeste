//! `#[derive(JsonSchema)]`: the schema of each form, held to what serde
//! sends (each struct is also serialized here, and the schema's
//! properties compared with the keys), and actions answering such types
//! described in the OpenAPI document (`json_schema/api.rs`).

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;
use serde_json::{Value, json};
use zeste::JsonSchema;
use zeste::api::openapi::Components;

/// The schema of `T`, and the components it named.
fn schema_of<T: JsonSchema>() -> (Value, Components) {
    let mut components = Components::default();
    let schema = T::schema(&mut components);
    (schema, components)
}

/// The schema `T`'s reference points to.
fn resolved<T: JsonSchema>() -> Value {
    let (schema, components) = schema_of::<T>();
    components
        .resolve(&schema)
        .expect("a schema of this document")
}

/// The keys of the object `value`, in order.
fn keys(value: &Value) -> Vec<&str> {
    value
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect()
}

/// A geocoder's result.
#[derive(Serialize, JsonSchema)]
pub struct Geocoded {
    pub lat: f64,
    pub lng: f64,
}

/// What `geolocate` answers.
#[derive(Serialize, JsonSchema)]
pub struct Geolocated {
    /// Which geocoder answered.
    pub rtype: String,
    /// Absent when nothing was found.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Geocoded>,
    /// May be null, always sent.
    pub note: Option<String>,
    #[serde(skip)]
    pub hidden: i64,
    #[serde(rename = "type")]
    pub kind: String,
    #[schema(description = "")]
    /// Not for the document.
    pub plain: bool,
}

#[test]
fn a_struct_with_named_fields() {
    let (schema, _) = schema_of::<Geolocated>();
    assert_eq!(schema, json!({ "$ref": "#/components/schemas/Geolocated" }));
    assert_eq!(
        resolved::<Geolocated>(),
        json!({
            "type": "object",
            "description": "What `geolocate` answers.",
            "properties": {
                "rtype": { "type": "string", "description": "Which geocoder answered." },
                "result": { "$ref": "#/components/schemas/Geocoded", "description": "Absent when nothing was found." },
                "note": { "type": ["string", "null"], "description": "May be null, always sent." },
                "type": { "type": "string" },
                "plain": { "type": "boolean" }
            },
            "required": ["rtype", "note", "type", "plain"]
        })
    );
    // The properties are the keys serde sends, in its order.
    let sent = serde_json::to_value(Geolocated {
        rtype: "ban".into(),
        result: Some(Geocoded { lat: 1.0, lng: 2.0 }),
        note: None,
        hidden: 3,
        kind: "x".into(),
        plain: true,
    })
    .unwrap();
    assert_eq!(keys(&sent), keys(&resolved::<Geolocated>()["properties"]));
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Renamed {
    pub first_name: String,
    #[serde(rename(serialize = "LAST", deserialize = "last"))]
    pub last_name: String,
    #[serde(default, alias = "n")]
    pub r#count: i32,
}

#[test]
fn names_as_serde_sends_them() {
    let sent = serde_json::to_value(Renamed {
        first_name: "a".into(),
        last_name: "b".into(),
        count: 1,
    })
    .unwrap();
    assert_eq!(keys(&sent), ["firstName", "LAST", "count"]);
    assert_eq!(keys(&resolved::<Renamed>()["properties"]), keys(&sent));
}

/// Meters, as a number.
#[derive(Serialize, JsonSchema)]
pub struct Meters(pub f64);

#[derive(Serialize, JsonSchema)]
pub struct Pair(pub i64, pub String);

#[derive(Serialize, JsonSchema)]
pub struct Nothing;

#[derive(Serialize, JsonSchema)]
#[serde(transparent)]
pub struct Wrapped {
    pub inner: Vec<i64>,
}

#[test]
fn newtypes_tuples_and_units() {
    assert_eq!(
        schema_of::<Meters>().0,
        json!({ "type": "number", "description": "Meters, as a number." })
    );
    assert_eq!(
        schema_of::<Pair>().0,
        json!({ "type": "array", "prefixItems": [{ "type": "integer" }, { "type": "string" }], "minItems": 2, "maxItems": 2 })
    );
    assert_eq!(schema_of::<Nothing>().0, json!({ "type": "null" }));
    assert_eq!(
        schema_of::<Wrapped>().0,
        json!({ "type": "array", "items": { "type": "integer" } })
    );
    assert_eq!(
        serde_json::to_value(Pair(1, "a".into())).unwrap(),
        json!([1, "a"])
    );
}

/// A day's state.
#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Open now.
    OpenNow,
    Closed,
    #[serde(skip)]
    #[allow(dead_code)]
    Unknown,
}

#[test]
fn unit_variants_are_a_string() {
    assert_eq!(
        resolved::<State>(),
        json!({
            "type": "string",
            "enum": ["open_now", "closed"],
            "description": "A day's state.\n\n- `open_now`: Open now."
        })
    );
    assert_eq!(
        serde_json::to_value(State::OpenNow).unwrap(),
        json!("open_now")
    );
}

#[derive(Serialize, JsonSchema)]
pub enum External {
    Empty,
    Count(i64),
    Point { x: i32, y: i32 },
    Pair(i32, i32),
}

#[derive(Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Internal {
    Empty,
    Point { x: i32 },
    Place(Geocoded),
}

#[derive(Serialize, JsonSchema)]
#[serde(tag = "t", content = "c")]
pub enum Adjacent {
    Empty,
    Count(i64),
}

/// Either a count or a place.
#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
pub enum Untagged {
    Count(i64),
    Place(Geocoded),
    Nothing,
}

#[test]
fn enums_in_serde_s_four_representations() {
    let (external, components) = schema_of::<External>();
    assert_eq!(
        components.resolve(&external).unwrap(),
        json!({ "oneOf": [
            { "type": "string", "const": "Empty" },
            { "type": "object", "properties": { "Count": { "type": "integer" } }, "required": ["Count"] },
            { "type": "object", "properties": { "Point": {
                "type": "object",
                "properties": { "x": { "type": "integer" }, "y": { "type": "integer" } },
                "required": ["x", "y"]
            } }, "required": ["Point"] },
            { "type": "object", "properties": { "Pair": {
                "type": "array", "prefixItems": [{ "type": "integer" }, { "type": "integer" }], "minItems": 2, "maxItems": 2
            } }, "required": ["Pair"] }
        ] })
    );
    assert_eq!(
        serde_json::to_value(External::Point { x: 1, y: 2 }).unwrap(),
        json!({ "Point": { "x": 1, "y": 2 } })
    );

    let internal = resolved::<Internal>();
    assert_eq!(
        internal["oneOf"][1],
        json!({ "type": "object",
                "properties": { "kind": { "type": "string", "const": "point" }, "x": { "type": "integer" } },
                "required": ["kind", "x"] })
    );
    assert_eq!(
        internal["oneOf"][2]["allOf"][1],
        json!({ "$ref": "#/components/schemas/Geocoded" })
    );
    assert_eq!(
        serde_json::to_value(Internal::Point { x: 1 }).unwrap(),
        json!({ "kind": "point", "x": 1 })
    );

    assert_eq!(
        resolved::<Adjacent>()["oneOf"][1],
        json!({ "type": "object",
                "properties": { "t": { "type": "string", "const": "Count" }, "c": { "type": "integer" } },
                "required": ["t", "c"] })
    );

    assert_eq!(
        resolved::<Untagged>(),
        json!({
            "anyOf": [
                { "type": "integer" },
                { "$ref": "#/components/schemas/Geocoded" },
                { "type": "null" }
            ],
            "description": "Either a count or a place."
        })
    );
    assert_eq!(
        serde_json::to_value(Untagged::Nothing).unwrap(),
        Value::Null
    );
}

/// An action's answer in an envelope: the data, and a message.
#[derive(Serialize, JsonSchema)]
pub struct Envelope<D> {
    pub data: D,
    pub message: String,
}

#[test]
fn generic_instances_are_named_apart() {
    let mut components = Components::default();
    let a = Envelope::<Geocoded>::schema(&mut components);
    let b = Envelope::<Vec<i64>>::schema(&mut components);
    assert_eq!(
        a,
        json!({ "$ref": "#/components/schemas/Envelope_for_Geocoded" })
    );
    assert_eq!(
        b,
        json!({ "$ref": "#/components/schemas/Envelope_for_Array_of_i64" })
    );
    assert_eq!(
        components.resolve(&b).unwrap()["properties"]["data"],
        json!({ "type": "array", "items": { "type": "integer" } })
    );
}

#[derive(Serialize, JsonSchema)]
pub struct Flattened {
    pub id: i64,
    #[serde(flatten)]
    pub place: Geocoded,
    #[serde(flatten)]
    pub extra: BTreeMap<String, i64>,
}

#[derive(Serialize, JsonSchema)]
pub struct OptionallyFlattened {
    pub id: i64,
    #[serde(flatten)]
    pub place: Option<Geocoded>,
}

/// A generic type that flattens its parameter: an object for every
/// instance.
#[derive(Serialize, JsonSchema)]
pub struct WithId<T> {
    pub id: i64,
    #[serde(flatten)]
    pub inner: T,
}

#[test]
fn flattened_fields_bring_their_keys() {
    assert_eq!(
        resolved::<WithId<Geocoded>>()["required"],
        json!(["id", "lat", "lng"])
    );
    let schema = resolved::<Flattened>();
    assert_eq!(
        schema,
        json!({
            "type": "object",
            "properties": {
                "id": { "type": "integer" },
                "lat": { "type": "number" },
                "lng": { "type": "number" }
            },
            "required": ["id", "lat", "lng"],
            "additionalProperties": { "type": "integer" }
        })
    );
    let sent = serde_json::to_value(Flattened {
        id: 1,
        place: Geocoded { lat: 1.0, lng: 2.0 },
        extra: BTreeMap::from([("more".to_owned(), 3)]),
    })
    .unwrap();
    assert_eq!(keys(&sent), ["id", "lat", "lng", "more"]);
    assert_eq!(resolved::<OptionallyFlattened>()["required"], json!(["id"]));
}

/// Two types named alike, in two modules.
mod one {
    #[derive(serde::Serialize, zeste::JsonSchema)]
    pub struct Data {
        pub a: i64,
    }
}
mod two {
    #[derive(serde::Serialize, zeste::JsonSchema)]
    pub struct Data {
        pub b: String,
    }
}

#[test]
fn two_types_of_one_name_are_two_schemas() {
    let mut components = Components::default();
    let a = one::Data::schema(&mut components);
    let b = two::Data::schema(&mut components);
    assert_eq!(a, json!({ "$ref": "#/components/schemas/Data" }));
    assert_eq!(
        b,
        json!({ "$ref": "#/components/schemas/json_schema.two.Data" })
    );
    assert_eq!(
        components.resolve(&b).unwrap()["properties"]["b"],
        json!({ "type": "string" })
    );
    // Asked again, each is its own.
    assert_eq!(one::Data::schema(&mut components), a);
    assert_eq!(two::Data::schema(&mut components), b);
}

#[derive(Serialize, JsonSchema)]
pub struct Written {
    #[serde(serialize_with = "as_text")]
    #[schema(as = String)]
    pub count: i64,
}

fn as_text<S: serde::Serializer>(count: &i64, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&count.to_string())
}

#[test]
fn a_field_written_by_a_function_says_what_it_sends() {
    assert_eq!(
        resolved::<Written>()["properties"]["count"],
        json!({ "type": "string" })
    );
    assert_eq!(
        serde_json::to_value(Written { count: 3 }).unwrap(),
        json!({ "count": "3" })
    );
}

#[test]
fn an_optional_choice_may_be_null() {
    // `enum` holds whatever `type` says: `null` is among its values.
    assert_eq!(
        schema_of::<Option<State>>().0,
        json!({ "anyOf": [{ "$ref": "#/components/schemas/State" }, { "type": "null" }] })
    );
    assert_eq!(
        zeste::api::openapi::nullable(json!({ "type": "string", "enum": ["a", "b"] })),
        json!({ "type": ["string", "null"], "enum": ["a", "b", null] })
    );
}

#[test]
fn maps_sets_and_tuples() {
    assert_eq!(
        schema_of::<HashMap<String, i64>>().0,
        json!({ "type": "object", "additionalProperties": { "type": "integer" } })
    );
    assert_eq!(
        schema_of::<BTreeMap<i64, String>>().0,
        json!({ "type": "object", "additionalProperties": { "type": "string" }, "propertyNames": { "pattern": "^-?[0-9]+$" } })
    );
    assert_eq!(
        schema_of::<std::collections::BTreeSet<String>>().0,
        json!({ "type": "array", "items": { "type": "string" }, "uniqueItems": true })
    );
    assert_eq!(
        schema_of::<(i64, Option<String>)>().0,
        json!({ "type": "array", "prefixItems": [{ "type": "integer" }, { "type": ["string", "null"] }], "minItems": 2, "maxItems": 2 })
    );
    assert_eq!(
        serde_json::to_value(BTreeMap::from([(1i64, "a")])).unwrap(),
        json!({ "1": "a" })
    );
}

// A body: what serde reads. An `Option` and a `default` may be absent,
// `skip_deserializing` is not read, `rename(deserialize)` names it,
// `deny_unknown_fields` closes the object.
#[derive(serde::Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Sent {
    /// Always there.
    pub name: String,
    pub note: Option<String>,
    #[serde(default)]
    pub count: i64,
    #[serde(skip_deserializing)]
    pub computed: i64,
    #[serde(rename(serialize = "out", deserialize = "in"))]
    pub renamed: bool,
}

/// What serde reads is what it sends: one component.
#[derive(serde::Deserialize, Serialize, JsonSchema)]
pub struct Same {
    pub lat: f64,
    pub lng: f64,
}

/// Read from another type.
#[derive(serde::Deserialize, JsonSchema)]
#[serde(from = "Same")]
pub struct FromSame {
    pub place: (f64, f64),
}

impl From<Same> for FromSame {
    fn from(same: Same) -> FromSame {
        FromSame {
            place: (same.lat, same.lng),
        }
    }
}

#[test]
fn a_body_is_described_as_serde_reads_it() {
    let mut components = Components::default();
    let read = <Sent as JsonSchema>::read_schema(&mut components);
    assert_eq!(read, json!({ "$ref": "#/components/schemas/SentRequest" }));
    assert_eq!(
        components.resolve(&read).unwrap(),
        json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Always there." },
                "note": { "type": ["string", "null"] },
                "count": { "type": "integer" },
                "in": { "type": "boolean" }
            },
            "required": ["name", "in"],
            "additionalProperties": false
        })
    );
    // As it is sent: every field, required, the sent names.
    let sent = <Sent as JsonSchema>::schema(&mut components);
    let sent = components.resolve(&sent).unwrap();
    assert_eq!(
        sent["required"],
        json!(["name", "note", "count", "computed", "out"])
    );
    assert!(sent.get("additionalProperties").is_none());

    // The same both ways: one component, its own name.
    let same = <Same as JsonSchema>::read_schema(&mut components);
    assert_eq!(same, json!({ "$ref": "#/components/schemas/Same" }));
    assert_eq!(
        <Same as JsonSchema>::schema(&mut components),
        json!({ "$ref": "#/components/schemas/Same" })
    );
    // `from` reads the other type; a `Vec` reads its items.
    assert_eq!(
        <Vec<FromSame> as JsonSchema>::read_schema(&mut components),
        json!({ "type": "array", "items": { "$ref": "#/components/schemas/Same" } })
    );
}

#[test]
fn any_json_is_said() {
    const { assert!(<Value as JsonSchema>::ANY_JSON) };
    const { assert!(<Vec<Option<Value>> as JsonSchema>::ANY_JSON) };
    const { assert!(<HashMap<String, Value> as JsonSchema>::ANY_JSON) };
    const { assert!(!<zeste::api::AnyJson as JsonSchema>::ANY_JSON) };
    const { assert!(!<Same as JsonSchema>::ANY_JSON) };
    let mut components = Components::default();
    assert_eq!(
        <zeste::api::AnyJson as JsonSchema>::schema(&mut components),
        json!({ "description": "Any JSON." })
    );
    // Read and written as the value it holds.
    let any: zeste::api::AnyJson = serde_json::from_value(json!({ "a": [1] })).unwrap();
    assert_eq!(any["a"][0], 1);
    assert_eq!(serde_json::to_value(&any).unwrap(), json!({ "a": [1] }));
}

#[path = "json_schema/api.rs"]
mod api;

/// What a typed JSON column holds, its doc comments the descriptions.
#[derive(Serialize, JsonSchema)]
pub struct MappingStats {
    /// Bill lines of the last six months.
    pub billitems_6m: i64,
    pub storages_6m: Vec<i64>,
}

#[test]
fn a_json_column_is_described_by_its_type() {
    use zeste::prelude::Json;
    let (schema, components) = schema_of::<Json<MappingStats>>();
    assert_eq!(
        schema,
        json!({ "$ref": "#/components/schemas/MappingStats" })
    );
    let resolved = components.resolve(&schema).unwrap();
    assert_eq!(
        keys(&resolved["properties"]),
        ["billitems_6m", "storages_6m"]
    );
    assert_eq!(
        resolved["properties"]["billitems_6m"]["description"],
        "Bill lines of the last six months."
    );
    // Any JSON stays `{}`, and is said to be any.
    assert_eq!(schema_of::<Json>().0, json!({}));
    const { assert!(<Json as JsonSchema>::ANY_JSON) };
    const { assert!(!<Json<MappingStats> as JsonSchema>::ANY_JSON) };
}
