//! Who may call an operation ([`allowed`], from a resource's or a view's
//! rules: the document's `x-allowed`, what [`Documents::for_user`] cuts
//! by), and the answers of a refusal (`400`, `401`, `403`, `404`, `409`,
//! `413`, `429`), their schemas named once ([`refusals`]).

use serde_json::{Map, Value, json};

use super::Components;
use crate::permissions::{Actions, Who};

pub(super) fn who(who: &Who) -> String {
    match who {
        Who::Anyone => "anyone".to_owned(),
        Who::Authenticated => "authenticated".to_owned(),
        Who::Staff => "staff".to_owned(),
        Who::Superuser => "superuser".to_owned(),
        Who::Group(patterns) => format!("group({})", patterns.join(", ")),
    }
}

/// The schema `Error`, `{"detail": "…"}`, named once.
pub(super) fn error(components: &mut Components) -> Value {
    components.named("Error", |_| {
        json!({
            "type": "object",
            "description": "A refusal, said in a sentence.",
            "properties": { "detail": { "type": "string" } },
            "required": ["detail"],
        })
    })
}

/// The answers of a refusal, by their codes: their schemas named once in
/// the document.
pub(super) fn refusals(components: &mut Components, codes: &[&str]) -> Map<String, Value> {
    let error = error(components);
    let field_errors = components.named("FieldErrors", |_| {
        json!({
            "type": "object",
            "description": "A refusal of the request's fields or parameters: the messages \
                of each, by its name (`non_field_errors` for the whole); a JSON field's, \
                by its keys and indexes.",
            "additionalProperties": {
                "anyOf": [
                    { "type": "array", "items": { "type": "string" } },
                    { "$ref": "#/components/schemas/FieldErrors" },
                ],
            },
        })
    });
    let referenced = components.named("Referenced", |_| {
        json!({
            "type": "object",
            "description": "A deletion refused: rows still point to the object.",
            "properties": {
                "detail": { "type": "string" },
                "referenced_by": {
                    "type": "string",
                    "description": "The table and column that point to it: `table.column`.",
                },
            },
            "required": ["detail", "referenced_by"],
        })
    });
    let body = |description: &str, schema: &Value| {
        json!({
            "description": description,
            "content": { "application/json": { "schema": schema } },
        })
    };
    let describe = |code: &str| match code {
        "400" => body(
            "Refused: a message, or the messages per field or parameter.",
            &json!({ "anyOf": [field_errors, error] }),
        ),
        "401" => body("No credentials, or wrong ones.", &error),
        "403" => body("Signed in, but not allowed.", &error),
        "409" => body("Refused: rows still point to the object.", &referenced),
        "413" => body("The body is larger than the operation reads.", &error),
        "429" => {
            let mut answer = body(
                "Throttled: too many requests; `Retry-After` says when one will be let through.",
                &error,
            );
            answer["headers"] = json!({
                "Retry-After": {
                    "description": "The seconds to wait before the next request.",
                    "schema": { "type": "integer" },
                },
            });
            answer
        }
        _ => body("Not found, or outside what the user may see.", &error),
    };
    codes
        .iter()
        .map(|c| ((*c).to_owned(), describe(c)))
        .collect()
}

/// Who the rules let run `action`, as the document names them, and
/// whether anyone may: `None` when nobody may.
pub(super) fn allowed(rules: &[(Who, Actions)], action: &str) -> Option<(Vec<String>, bool)> {
    let allowed: Vec<&(Who, Actions)> = rules
        .iter()
        .filter(|rule| match rule.1 {
            Actions::All => true,
            Actions::Only(names) => names.contains(&action),
        })
        .collect();
    if allowed.is_empty() {
        return None;
    }
    let mut names: Vec<String> = allowed.iter().map(|rule| who(&rule.0)).collect();
    names.dedup();
    let open = allowed.iter().any(|rule| matches!(rule.0, Who::Anyone));
    Some((names, open))
}
