//! The refusals an action says it may answer
//! (`answers(409, 422 = CompileErrors)`), in its operation: each under its
//! status, described by its reason ("Conflict"), its body zeste's `Error`
//! or the action's type. A typed one replaces what zeste says of that
//! status.

use serde_json::{Map, Value, json};

use super::Components;
use super::refusals::{error, refusals};
use crate::ActionAnswer;

/// The answers of `declared`, by their statuses: a bare `429` is zeste's
/// own (its `Retry-After`), another bare status `Error`.
pub(crate) fn declared(
    components: &mut Components,
    declared: &[(u16, Option<Value>)],
) -> Map<String, Value> {
    let mut answers = Map::new();
    for (status, schema) in declared {
        let code = status.to_string();
        let answer = match schema {
            None if *status == 429 => refusals(components, &["429"]).remove("429"),
            None => Some(answer(*status, &error(components))),
            Some(schema) => Some(answer(*status, schema)),
        };
        answers.extend(answer.map(|a| (code, a)));
    }
    answers
}

/// The declared answers of an action, their schemas written.
pub(crate) fn schemas(
    components: &mut Components,
    answers: &[ActionAnswer],
) -> Vec<(u16, Option<Value>)> {
    answers
        .iter()
        .map(|a| (a.status, a.schema.map(|schema| schema(components))))
        .collect()
}

/// A status's answer: its reason, its body of `schema`.
fn answer(status: u16, schema: &Value) -> Value {
    json!({
        "description": format!("{}.", reason(status)),
        "content": { "application/json": { "schema": schema } },
    })
}

/// A refusal's reason, as RFC 9110 names it ("Unprocessable content").
fn reason(status: u16) -> &'static str {
    match status {
        400 => "Bad request",
        401 => "Unauthorized",
        402 => "Payment required",
        403 => "Forbidden",
        404 => "Not found",
        405 => "Method not allowed",
        406 => "Not acceptable",
        407 => "Proxy authentication required",
        408 => "Request timeout",
        409 => "Conflict",
        410 => "Gone",
        411 => "Length required",
        412 => "Precondition failed",
        413 => "Content too large",
        414 => "URI too long",
        415 => "Unsupported media type",
        416 => "Range not satisfiable",
        417 => "Expectation failed",
        421 => "Misdirected request",
        422 => "Unprocessable content",
        423 => "Locked",
        424 => "Failed dependency",
        425 => "Too early",
        426 => "Upgrade required",
        428 => "Precondition required",
        429 => "Too many requests",
        431 => "Request header fields too large",
        451 => "Unavailable for legal reasons",
        501 => "Not implemented",
        502 => "Bad gateway",
        503 => "Service unavailable",
        504 => "Gateway timeout",
        505 => "HTTP version not supported",
        507 => "Insufficient storage",
        508 => "Loop detected",
        511 => "Network authentication required",
        _ if status < 500 => "Refused",
        _ => "Failed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bare status is `Error`'s, a typed one its type's; a bare 429
    /// zeste's, with its `Retry-After`.
    #[test]
    fn each_status_described() {
        let mut components = Components::default();
        let typed = json!({ "type": "object" });
        let answers = declared(
            &mut components,
            &[(409, None), (422, Some(typed.clone())), (429, None)],
        );
        assert_eq!(answers["409"]["description"], "Conflict.");
        assert_eq!(
            answers["409"]["content"]["application/json"]["schema"]["$ref"],
            "#/components/schemas/Error"
        );
        assert_eq!(answers["422"]["description"], "Unprocessable content.");
        assert_eq!(
            answers["422"]["content"]["application/json"]["schema"],
            typed
        );
        assert!(answers["429"]["headers"]["Retry-After"].is_object());
        assert_eq!(reason(499), "Refused");
    }
}
