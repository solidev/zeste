//! An SSE action's events, named for the tools that read OpenAPI 3.1.
//!
//! An `#[action(GET, sse)]` answers `text/event-stream`, each event's data
//! described by `itemSchema` (OpenAPI 3.2's name). A 3.1 tool, such as
//! openapi-typescript, reads only `schema` (a string) and loses the
//! event's type. So every event schema is a component (an event written
//! inline becomes `{OperationId}Event`), `itemSchema` is a `$ref` to it,
//! and the operation names it in `x-sse-event`: a front end then reads
//! `components["schemas"]["Moved"]` for the data its `EventSource` gets.
//!
//! An enum of events (`#[derive(SseEvents)]`) names its events: each
//! event's data is a component (an inline one `{OperationId}{Name}`),
//! `itemSchema` a `oneOf` of them, and the operation maps each name to its
//! component in `x-sse-events` (`{"progress": "Progress"}`).

use serde_json::{Map, Value, json};

use crate::sse::NAMES;

const STREAM: &str = "text/event-stream";
const PREFIX: &str = "#/components/schemas/";

/// What an operation's stream sends: one type of event, or events by name.
enum Sent {
    One(String),
    Named(Map<String, Value>),
}

/// Names the events of every SSE operation of `paths`, the inline ones
/// added to `schemas`.
pub(super) fn name_events(paths: &mut Map<String, Value>, schemas: &mut Map<String, Value>) {
    for item in paths.values_mut() {
        let Some(item) = item.as_object_mut() else {
            continue;
        };
        for operation in item.values_mut() {
            match events_of(operation, schemas) {
                Some(Sent::One(name)) => operation["x-sse-event"] = json!(name),
                Some(Sent::Named(names)) => operation["x-sse-events"] = Value::Object(names),
                None => {}
            }
        }
    }
}

/// The events of `operation`'s stream, their schemas made `$ref`s when
/// they were inline; `None` for an operation that answers no events.
fn events_of(operation: &mut Value, schemas: &mut Map<String, Value>) -> Option<Sent> {
    let id = operation["operationId"].as_str().unwrap_or("stream");
    let id = pascal(id);
    let responses = operation.get_mut("responses")?.as_object_mut()?;
    let mut sent = None;
    for response in responses.values_mut() {
        let Some(stream) = response.pointer_mut(&format!("/content/{}", escape(STREAM))) else {
            continue;
        };
        let Some(event) = stream.get("itemSchema").cloned() else {
            continue;
        };
        sent = Some(match event.get(NAMES).and_then(Value::as_object) {
            Some(named) => Sent::Named(named_events(stream, named, &id, schemas)),
            None => Sent::One(one_event(stream, event, &id, schemas)),
        });
    }
    sent
}

/// A stream of one type of event: its component's name.
fn one_event(
    stream: &mut Value,
    event: Value,
    id: &str,
    schemas: &mut Map<String, Value>,
) -> String {
    let name = component(event, &format!("{id}Event"), schemas);
    stream["itemSchema"] = reference(&name);
    stream["schema"]["description"] = json!(format!(
        "Server-sent events: each event's data is a `{name}`."
    ));
    name
}

/// A stream of events by name: each name's component.
fn named_events(
    stream: &mut Value,
    named: &Map<String, Value>,
    id: &str,
    schemas: &mut Map<String, Value>,
) -> Map<String, Value> {
    let mut names = Map::new();
    for (event, schema) in named {
        let name = component(schema.clone(), &format!("{id}{}", pascal(event)), schemas);
        names.insert(event.clone(), json!(name));
    }
    // Each component once: two events may carry one type, and `oneOf`
    // wants its data to match one schema only.
    let mut one_of: Vec<Value> = Vec::new();
    for name in names.values() {
        let schema = reference(name.as_str().unwrap_or_default());
        if !one_of.contains(&schema) {
            one_of.push(schema);
        }
    }
    stream["itemSchema"] = json!({ "oneOf": one_of });
    let said: Vec<String> = names
        .iter()
        .map(|(event, name)| format!("`{event}` (a `{}`)", name.as_str().unwrap_or_default()))
        .collect();
    stream["schema"]["description"] = json!(format!(
        "Server-sent events, each named (`event:`), its data: {}.",
        said.join(", ")
    ));
    names
}

/// The component `schema` is: the one it refers to, or itself added
/// under `inline`.
fn component(schema: Value, inline: &str, schemas: &mut Map<String, Value>) -> String {
    match schema["$ref"].as_str().and_then(|r| r.strip_prefix(PREFIX)) {
        Some(name) => name.to_owned(),
        None => {
            schemas.entry(inline.to_owned()).or_insert(schema);
            inline.to_owned()
        }
    }
}

/// A `$ref` to the component `name`.
fn reference(name: &str) -> Value {
    json!({ "$ref": format!("{PREFIX}{name}") })
}

/// A JSON pointer's segment: `/` and `~` escaped.
fn escape(segment: &str) -> String {
    segment.replace('~', "~0").replace('/', "~1")
}

/// `stations_moves` → `StationsMoves`.
fn pascal(id: &str) -> String {
    id.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            let first = chars.next().map(|c| c.to_ascii_uppercase());
            first.into_iter().chain(chars).collect::<String>()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(item_schema: Value) -> Map<String, Value> {
        let operation = json!({
            "operationId": "stations_moves",
            "responses": { "200": { "content": { STREAM: {
                "schema": { "type": "string" },
                "itemSchema": item_schema,
            } } } }
        });
        let mut paths = Map::new();
        paths.insert("/stations/moves".to_owned(), json!({ "get": operation }));
        paths
    }

    #[test]
    fn a_component_event_is_named() {
        let (mut paths, mut schemas) = (
            paths(json!({ "$ref": "#/components/schemas/Moved" })),
            Map::new(),
        );
        name_events(&mut paths, &mut schemas);
        let get = &paths["/stations/moves"]["get"];
        assert_eq!(get["x-sse-event"], "Moved");
        assert!(schemas.is_empty());
        let stream = &get["responses"]["200"]["content"][STREAM];
        assert_eq!(stream["schema"]["type"], "string");
        assert!(
            stream["schema"]["description"]
                .as_str()
                .unwrap()
                .contains("`Moved`")
        );
    }

    #[test]
    fn an_inline_event_becomes_a_component() {
        let event = json!({ "type": "object", "properties": { "n": { "type": "integer" } } });
        let (mut paths, mut schemas) = (paths(event.clone()), Map::new());
        name_events(&mut paths, &mut schemas);
        let get = &paths["/stations/moves"]["get"];
        assert_eq!(get["x-sse-event"], "StationsMovesEvent");
        assert_eq!(schemas["StationsMovesEvent"], event);
        assert_eq!(
            get["responses"]["200"]["content"][STREAM]["itemSchema"]["$ref"],
            "#/components/schemas/StationsMovesEvent"
        );
    }

    #[test]
    fn events_by_name_are_components_each() {
        let progress = json!({ "$ref": "#/components/schemas/Progress" });
        let enumeration = json!({
            "oneOf": [progress.clone(), { "type": "string" }],
            NAMES: { "progress": progress, "line": { "type": "string" } },
        });
        let (mut paths, mut schemas) = (paths(enumeration), Map::new());
        name_events(&mut paths, &mut schemas);
        let get = &paths["/stations/moves"]["get"];
        assert_eq!(
            get["x-sse-events"],
            json!({ "progress": "Progress", "line": "StationsMovesLine" })
        );
        assert!(get.get("x-sse-event").is_none());
        assert_eq!(schemas["StationsMovesLine"], json!({ "type": "string" }));
        let stream = &get["responses"]["200"]["content"][STREAM];
        assert_eq!(
            stream["itemSchema"],
            json!({ "oneOf": [
                { "$ref": "#/components/schemas/Progress" },
                { "$ref": "#/components/schemas/StationsMovesLine" },
            ] })
        );
        let said = stream["schema"]["description"].as_str().unwrap();
        assert!(said.contains("`progress` (a `Progress`)"), "{said}");
    }

    #[test]
    fn a_json_operation_is_left_alone() {
        let mut paths = Map::new();
        let operation =
            json!({ "responses": { "200": { "content": { "application/json": {} } } } });
        paths.insert("/x".to_owned(), json!({ "get": operation.clone() }));
        name_events(&mut paths, &mut Map::new());
        assert_eq!(paths["/x"]["get"], operation);
    }
}
