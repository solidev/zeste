//! Forms in the document (`multipart/form-data`): the body of an action
//! that reads [`Uploads`](crate::Uploads) (the parts its `parts(..)`
//! names), and an input with `Upload` fields, which a form can send
//! beside its JSON (its files as binary parts, its other fields as text
//! parts).

use serde_json::{Map, Value, json};

use super::Components;
use crate::resource::{PartKind, Parts};

/// A file, as a part of a form.
fn binary() -> Value {
    json!({
        "type": "string",
        "format": "binary",
        "contentMediaType": "application/octet-stream",
    })
}

/// The `requestBody` of an action that reads `parts`: a form, required.
pub(crate) fn uploads_body(parts: Parts) -> Value {
    let schema = match parts {
        Parts::Any => json!({ "type": "object", "additionalProperties": binary() }),
        Parts::Named(named) => {
            let properties: Map<String, Value> = named
                .iter()
                .map(|part| {
                    let schema = match part.kind {
                        PartKind::File => binary(),
                        PartKind::Files => json!({ "type": "array", "items": binary() }),
                        PartKind::Text => json!({ "type": "string" }),
                        PartKind::Texts => {
                            json!({ "type": "array", "items": { "type": "string" } })
                        }
                    };
                    (part.name.to_owned(), schema)
                })
                .collect();
            json!({ "type": "object", "properties": properties })
        }
    };
    json!({
        "required": true,
        "content": { "multipart/form-data": { "schema": schema } },
    })
}

/// Is `schema` an `Upload`'s (in JSON: its name, its type, its content in
/// base64)?
fn is_upload(schema: &Value) -> bool {
    schema["properties"]["content"]["contentEncoding"] == "base64"
        && schema["properties"].get("name").is_some()
}

/// An input's schema as a form, when it has `Upload` fields: those as
/// binary parts (a list of them as several parts), the others as they
/// are, sent as text. `None` for an input without files.
pub(crate) fn input_form(components: &Components, body: &Value) -> Option<Value> {
    let mut schema = components.resolve(body)?;
    let properties = schema.get_mut("properties")?.as_object_mut()?;
    let mut files = false;
    for field in properties.values_mut() {
        if is_upload(field) {
            *field = binary();
            files = true;
        } else if is_upload(&field["items"]) {
            *field = json!({ "type": "array", "items": binary() });
            files = true;
        }
    }
    files.then_some(schema)
}
