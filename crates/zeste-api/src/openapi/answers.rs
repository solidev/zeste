//! What the document says an action answers, from its answer's schema:
//! JSON, an `sse` action's events (`text/event-stream`), or a file (its
//! type, and for a GET the ranges and `304`s its storage answers).

use serde_json::{Map, Value, json};

/// An answer's `content`: JSON of `schema`; a file's type (the schema a
/// [`Download`](crate::Download) action writes); an [`Sse`](crate::Sse)'s
/// events.
pub(crate) fn content(schema: Value) -> Value {
    match schema.get(crate::download::MARKER).and_then(Value::as_str) {
        Some(media_type) => crate::download::content(media_type),
        None => crate::sse::content(schema),
    }
}

/// The answers a GET that answers a file gives besides its own: a range
/// of it (`206`, its type's), a range outside it (`416`), the client's
/// copy current (`304`). None for another action.
pub(crate) fn of_a_file(schema: &Value, method: crate::Method) -> Map<String, Value> {
    let Some(media_type) = schema.get(crate::download::MARKER).and_then(Value::as_str) else {
        return Map::new();
    };
    if method != crate::Method::Get {
        return Map::new();
    }
    Map::from_iter([
        (
            "206".to_owned(),
            json!({
                "description": "A range of the file (`Range`).",
                "content": crate::download::content(media_type),
            }),
        ),
        (
            "304".to_owned(),
            json!({ "description": "The client's copy is current (`If-None-Match`)." }),
        ),
        (
            "416".to_owned(),
            json!({ "description": "The range asked is outside the file." }),
        ),
    ])
}
