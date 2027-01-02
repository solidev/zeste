//! [`JsonSchema`]: a type that says what its JSON looks like, what every
//! schema of the document is built from; [`ObjectSchema`] (sent as an
//! object) and [`JsonKey`] (a map's key), the bounds the derives ask for
//! so that serde's run-time refusals are compile errors; [`AnyJson`], any
//! JSON said so.
//!
//! The implementations for the usual types are in `values.rs` (plain
//! values, zeste's column types, geometries) and `containers.rs` (options,
//! lists, sets, maps, pointers, tuples).

use serde_json::{Value, json};

use super::{Components, short_name};

/// A type that can say what its JSON looks like. Implemented for the usual
/// types; the `Serializer` and `Row` derives implement it for an output
/// and a row, `#[derive(JsonSchema)]` for a struct or
/// an enum of the application, reading its serde attributes.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no JSON schema",
    label = "this type cannot be described in the OpenAPI document",
    note = "derive it: `#[derive(serde::Serialize, zeste::JsonSchema)]` on `{Self}` \
            (`Deserialize` for a body); an output is `#[derive(Serializer)]`, rows \
            `#[derive(Row)]`",
    note = "or implement `zeste::api::openapi::JsonSchema` by hand; any JSON, said so, \
            is `zeste::api::AnyJson`"
)]
pub trait JsonSchema {
    /// Its schema as it is sent.
    fn schema(components: &mut Components) -> Value;

    /// Its schema as it is read (an action's body): the same, unless serde
    /// reads it otherwise (an `Option` field may be absent, `default`,
    /// `skip_deserializing`, `deny_unknown_fields`…), which
    /// `#[derive(JsonSchema)]` says.
    fn read_schema(components: &mut Components) -> Value {
        Self::schema(components)
    }

    /// What of `sent`, a body as it was sent, its limits refuse
    /// (`#[schema(max_length = 254)]`), added to `mistakes` at its place;
    /// `#[derive(JsonSchema)]` writes it. Nothing by default. What is not
    /// of the type is left to serde.
    fn check<'a>(sent: &'a Value, mistakes: &mut super::Mistakes<'a>) {
        let _ = (sent, mistakes);
    }

    /// The name its schema has among the components, when it has one: a
    /// generic type's instances are named after it
    /// (`Envelope_for_StationOut`). The type's own name by default.
    fn schema_name() -> String {
        short_name(std::any::type_name::<Self>())
    }

    /// Any JSON, said nowhere: a `serde_json::Value`, and what holds one
    /// (`Vec<Value>`, `Option<Value>`, a map of them). An action may not
    /// answer nor read one: it says so with [`AnyJson`].
    const ANY_JSON: bool = false;

    /// Events sent as they come ([`Sse`](crate::Sse)): an action answers
    /// them only when it is `#[action(GET, sse)]`.
    #[doc(hidden)]
    const EVENTS: bool = false;

    /// A file ([`Download`](crate::Download)): an action answers one only
    /// when its return type says it, `Result<Download, ApiError>`.
    #[doc(hidden)]
    const FILE: bool = false;
}

/// Any JSON, said so: what an action answers or reads when its JSON has no
/// shape worth describing (a third party's answer passed along, a body
/// read key by key). Described as `{}`, any JSON; serde reads and writes
/// the value it holds.
///
/// ```ignore
/// # // from: examples/api/src/signals.rs#any-json
/// /// Any other signal, whose shape is the signalling system's: acknowledged
/// /// by its kind.
/// #[endpoint(POST, path = "signals/other", rule(staff))]
/// pub async fn other(_ctx: &Ctx, #[body] signal: AnyJson) -> Result<AnyJson, ApiError> {
///     let kind = signal["kind"].as_str().unwrap_or("unknown");
///     Ok(AnyJson(json!({ "received": kind })))
/// }
/// ```
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct AnyJson(pub Value);

impl std::ops::Deref for AnyJson {
    type Target = Value;
    fn deref(&self) -> &Value {
        &self.0
    }
}

impl std::ops::DerefMut for AnyJson {
    fn deref_mut(&mut self) -> &mut Value {
        &mut self.0
    }
}

impl From<Value> for AnyJson {
    fn from(value: Value) -> AnyJson {
        AnyJson(value)
    }
}

impl From<AnyJson> for Value {
    fn from(value: AnyJson) -> Value {
        value.0
    }
}

impl JsonSchema for AnyJson {
    fn schema(_: &mut Components) -> Value {
        json!({ "description": "Any JSON." })
    }
}

/// A type that is sent as a JSON object: what `#[serde(flatten)]` can
/// spread into another object, and what an internally tagged enum's
/// newtype variant must hold. serde refuses anything else when the value
/// is written, at run time; the derive asks for this when the code
/// compiles.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not sent as an object: its keys cannot be spread into another object",
    label = "not an object",
    note = "`#[serde(flatten)]` and a variant of `#[serde(tag = ..)]` spread an object's keys: \
            a struct with named fields, a map, an output or a row; serde refuses anything \
            else when the value is written"
)]
pub trait ObjectSchema: JsonSchema {}

/// A type that can be a map's key in JSON: written as a string.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be a key of a JSON object",
    label = "a map's keys are sent as strings",
    note = "a map sent as JSON is keyed by text or by integers"
)]
pub trait JsonKey {
    /// What the keys look like (`propertyNames`), when not any text.
    fn names() -> Option<Value> {
        None
    }
}

/// Any JSON: described as `{}`. Refused as an action's answer or body
/// ([`JsonSchema::ANY_JSON`]): [`AnyJson`] says it.
impl JsonSchema for Value {
    fn schema(_: &mut Components) -> Value {
        json!({})
    }

    const ANY_JSON: bool = true;
}

/// A JSON column: its type's schema, as sent and as read (`Json` alone:
/// any JSON, `{}`).
impl<T: JsonSchema> JsonSchema for zeste_query::Json<T> {
    fn schema(components: &mut Components) -> Value {
        T::schema(components)
    }
    fn read_schema(components: &mut Components) -> Value {
        T::read_schema(components)
    }
    fn check<'a>(sent: &'a Value, mistakes: &mut super::Mistakes<'a>) {
        T::check(sent, mistakes)
    }
    fn schema_name() -> String {
        T::schema_name()
    }
    const ANY_JSON: bool = T::ANY_JSON;
}

/// A typed key: its key's schema.
impl<M: zeste_query::KeyTag + 'static> JsonSchema for zeste_db::Id<M> {
    fn schema(_: &mut Components) -> Value {
        <zeste_db::Id<M> as zeste_query::Key>::schema()
    }
}
