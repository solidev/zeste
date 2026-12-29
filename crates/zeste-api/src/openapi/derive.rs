//! What `#[derive(JsonSchema)]` calls: the schema of an object, or of an
//! enum in serde's representations, built from its parts. The derive
//! reads the struct and its serde attributes; what the JSON looks like is
//! decided here, once, and tested here.

#[cfg(test)]
mod tests;

use serde_json::{Map, Value, json};

use super::Components;

/// The schema of an object: its properties in the order they are sent,
/// those always sent, what flattened types bring.
#[derive(Debug, Default)]
pub struct Object {
    properties: Map<String, Value>,
    required: Vec<String>,
    /// Schemas the object must also match: a flattened enum.
    all_of: Vec<Value>,
    /// The schema of the keys no property names: a flattened map.
    additional: Option<Value>,
}

impl Object {
    /// An object without properties yet.
    pub fn new() -> Object {
        Object::default()
    }

    /// A property whose value is always `value`: a tag (`#[serde(tag)]`).
    pub fn tag(&mut self, name: &str, value: &str) {
        self.property(
            name,
            json!({ "type": "string", "const": value }),
            true,
            None,
        );
    }

    /// A field: its schema, whether it is always sent, its description
    /// (`""`: none).
    pub fn property(
        &mut self,
        name: &str,
        schema: Value,
        required: bool,
        description: Option<&str>,
    ) {
        let schema = described(schema, description);
        if required && !self.required.iter().any(|r| r == name) {
            self.required.push(name.to_owned());
        }
        self.properties.insert(name.to_owned(), schema);
    }

    /// A field marked `#[serde(flatten)]`: its keys are this object's.
    /// `optional` when they may all be absent (an `Option`, or
    /// `skip_serializing_if`).
    pub fn flatten(&mut self, components: &Components, schema: Value, optional: bool) {
        let Some(resolved) = components.resolve(&schema) else {
            // A schema still being built (a type that holds itself): kept
            // as it is.
            self.all_of.push(schema);
            return;
        };
        // An `Option<T>`: `T`'s keys, or none. (An enum's `anyOf` is a
        // named schema, a `$ref`: not this.)
        if schema.get("$ref").is_none()
            && let Some(branches) = resolved.get("anyOf").and_then(Value::as_array)
            && branches.len() == 2
            && let Some(inner) = branches
                .iter()
                .find(|b| b.get("type").and_then(Value::as_str) != Some("null"))
            && branches
                .iter()
                .any(|b| b.get("type").and_then(Value::as_str) == Some("null"))
        {
            return self.flatten(components, inner.clone(), true);
        }
        if resolved.get("oneOf").is_some() || resolved.get("anyOf").is_some() {
            // An enum: one of its forms, beside this object's keys. When
            // it may be absent, nothing is said of it.
            if !optional {
                self.all_of.push(schema);
            }
            return;
        }
        if let Some(parts) = resolved.get("allOf").and_then(Value::as_array) {
            for part in parts {
                self.flatten(components, part.clone(), optional);
            }
        }
        if let Some(properties) = resolved.get("properties").and_then(Value::as_object) {
            for (name, property) in properties {
                self.properties
                    .entry(name.clone())
                    .or_insert_with(|| property.clone());
            }
        }
        if !optional && let Some(required) = resolved.get("required").and_then(Value::as_array) {
            for name in required.iter().filter_map(Value::as_str) {
                if !self.required.iter().any(|r| r == name) {
                    self.required.push(name.to_owned());
                }
            }
        }
        if let Some(additional) = resolved.get("additionalProperties") {
            self.additional = Some(match self.additional.take() {
                None => additional.clone(),
                Some(before) => json!({ "anyOf": [before, additional] }),
            });
        }
    }

    /// No key but its properties (`#[serde(deny_unknown_fields)]`, read).
    pub fn close(&mut self) {
        if self.additional.is_none() {
            self.additional = Some(Value::Bool(false));
        }
    }

    /// The object's schema, described.
    pub fn build(self, description: Option<&str>) -> Value {
        let mut object = json!({ "type": "object" });
        object["properties"] = Value::Object(self.properties);
        if !self.required.is_empty() {
            object["required"] = json!(self.required);
        }
        if let Some(additional) = self.additional {
            object["additionalProperties"] = additional;
        }
        let schema = match self.all_of.is_empty() {
            true => object,
            false => {
                let mut parts = vec![object];
                parts.extend(self.all_of);
                Value::Object(Map::from_iter([("allOf".to_owned(), Value::Array(parts))]))
            }
        };
        described(schema, description)
    }
}

/// The schema of `T` as serde reads it, as a component: the one its sent
/// schema has (`name`) when both are the same, `<name>Request` otherwise
/// (an `Option` field that may be absent, a `default`…).
pub fn read_named<T: ?Sized>(
    components: &mut Components,
    name: &str,
    sent: impl FnOnce(&mut Components) -> Value,
    read: impl Fn(&mut Components) -> Value,
) -> Value {
    let request = format!("{name}Request");
    // Built first to compare, then taken back: what they register is
    // dropped.
    let mark = components.mark();
    let sent_schema = sent(components);
    components.undo(mark);
    let mark = components.mark();
    let reference = components.named_type::<Read<T>>(&request, &read);
    let read_schema = components.resolve(&reference);
    components.undo(mark);
    match read_schema == Some(sent_schema) {
        true => components.named_type::<T>(name, read),
        false => components.named_type::<Read<T>>(&request, read),
    }
}

/// `T` as it is read: a name of its own among the components.
pub struct Read<T: ?Sized>(std::marker::PhantomData<T>);

/// `schema` with a description, when there is one.
pub fn described(mut schema: Value, description: Option<&str>) -> Value {
    if let Some(text) = description.filter(|t| !t.is_empty())
        && let Some(map) = schema.as_object_mut()
    {
        map.insert("description".to_owned(), json!(text));
    }
    schema
}

/// The schema of a tuple's items: an array of exactly so many.
pub fn tuple(items: Vec<Value>) -> Value {
    let n = items.len();
    json!({ "type": "array", "prefixItems": items, "minItems": n, "maxItems": n })
}

/// How an enum's variants are told apart (serde's representations).
#[derive(Debug, Clone, Copy)]
pub enum Tagging {
    /// `{"Variant": …}`, a unit variant as its name: serde's default.
    External,
    /// `#[serde(tag = "t")]`: `{"t": "Variant", …its fields}`.
    Internal(&'static str),
    /// `#[serde(tag = "t", content = "c")]`: `{"t": "Variant", "c": …}`.
    Adjacent(&'static str, &'static str),
    /// `#[serde(untagged)]`: the variant's content alone.
    Untagged,
}

/// What a variant holds.
pub enum Content {
    Unit,
    /// A newtype variant's inner type, or a tuple variant's array.
    Value(Value),
    /// A struct variant's fields.
    Fields(Object),
}

/// The schema of an enum, variant by variant.
#[derive(Debug)]
pub struct Enum {
    tagging: Tagging,
    branches: Vec<Value>,
    /// The unit variants' names and descriptions, while they are the only
    /// ones (a string's `enum`).
    units: Vec<(String, Option<String>)>,
    only_units: bool,
    untagged: bool,
}

impl Enum {
    /// An enum tagged as `tagging` says, without variants yet.
    pub fn new(tagging: Tagging) -> Enum {
        Enum {
            tagging,
            branches: Vec::new(),
            units: Vec::new(),
            only_units: true,
            untagged: matches!(tagging, Tagging::Untagged),
        }
    }

    /// A variant, as serde sends it: `name` is its name on the wire,
    /// `untagged` says `#[serde(untagged)]` on the variant.
    pub fn variant(
        &mut self,
        name: &str,
        content: Content,
        untagged: bool,
        description: Option<&str>,
    ) {
        let tagging = match untagged {
            true => Tagging::Untagged,
            false => self.tagging,
        };
        self.untagged |= untagged;
        let unit = matches!(content, Content::Unit);
        if unit && matches!(tagging, Tagging::External) {
            self.units
                .push((name.to_owned(), description.map(str::to_owned)));
        } else {
            self.only_units = false;
        }
        let branch = match (tagging, content) {
            (Tagging::External, Content::Unit) => json!({ "type": "string", "const": name }),
            (Tagging::External, Content::Value(schema)) => {
                let mut object = Object::new();
                object.property(name, schema, true, None);
                object.build(None)
            }
            (Tagging::External, Content::Fields(fields)) => {
                let mut object = Object::new();
                object.property(name, fields.build(None), true, None);
                object.build(None)
            }
            (Tagging::Internal(tag), Content::Unit)
            | (Tagging::Adjacent(tag, _), Content::Unit) => {
                let mut object = Object::new();
                object.tag(tag, name);
                object.build(None)
            }
            (Tagging::Internal(tag), Content::Value(schema)) => {
                // serde merges the tag into the inner object's keys:
                // its properties are resolved where it is flattened.
                json!({ "allOf": [
                    { "type": "object",
                      "properties": { tag: { "type": "string", "const": name } },
                      "required": [tag] },
                    schema
                ] })
            }
            (Tagging::Internal(tag), Content::Fields(fields)) => {
                let mut object = Object::new();
                object.tag(tag, name);
                object.properties.extend(fields.properties);
                object.required.extend(fields.required);
                object.all_of.extend(fields.all_of);
                object.additional = fields.additional;
                object.build(None)
            }
            (Tagging::Adjacent(tag, content), Content::Value(schema)) => {
                let mut object = Object::new();
                object.tag(tag, name);
                object.property(content, schema, true, None);
                object.build(None)
            }
            (Tagging::Adjacent(tag, content), Content::Fields(fields)) => {
                let mut object = Object::new();
                object.tag(tag, name);
                object.property(content, fields.build(None), true, None);
                object.build(None)
            }
            (Tagging::Untagged, Content::Unit) => json!({ "type": "null" }),
            (Tagging::Untagged, Content::Value(schema)) => schema,
            (Tagging::Untagged, Content::Fields(fields)) => fields.build(None),
        };
        self.branches.push(described(branch, description));
    }

    /// The enum's schema, described.
    pub fn build(self, description: Option<&str>) -> Value {
        if self.only_units && !self.units.is_empty() {
            let names: Vec<&str> = self.units.iter().map(|(n, _)| n.as_str()).collect();
            let listed: Vec<String> = self
                .units
                .iter()
                .filter_map(|(n, d)| d.as_ref().map(|d| format!("- `{n}`: {d}")))
                .collect();
            let text = match (description.filter(|d| !d.is_empty()), listed.is_empty()) {
                (Some(d), true) => Some(d.to_owned()),
                (Some(d), false) => Some(format!("{d}\n\n{}", listed.join("\n"))),
                (None, false) => Some(listed.join("\n")),
                (None, true) => None,
            };
            return described(json!({ "type": "string", "enum": names }), text.as_deref());
        }
        let mut branches = self.branches;
        let schema = match branches.len() {
            0 => json!({ "not": {} }),
            1 => branches.remove(0),
            _ if self.untagged => json!({ "anyOf": branches }),
            _ => json!({ "oneOf": branches }),
        };
        described(schema, description)
    }
}
