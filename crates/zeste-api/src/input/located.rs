//! A value that did not read, inside a JSON field: where serde stopped (the
//! keys and indexes from the field, `serde_path_to_error`), and what the
//! client is told there, DRF's words for the common cases (a missing key, a
//! value of another type), serde's sentence otherwise.

use crate::{Message, Msg};
use serde_path_to_error::Segment;

/// A JSON field's type (`Json<T>`, in an `Option` or not): its mistakes
/// are said at their keys; those of another field (a list of choices) at
/// the field, as before. Told by the type's name, which an input's field
/// generated from its model (a projection of the column's type) has too.
pub(super) fn in_json<T>() -> bool {
    std::any::type_name::<T>().contains("zeste_query::json::column::Json<")
}

/// The keys from the field to the mistake (an index as its number), and
/// its message; `None` for a mistake in the field's value itself, which
/// the field's own message says.
pub(super) fn located(
    error: &serde_path_to_error::Error<serde_json::Error>,
) -> Option<(Vec<String>, Message)> {
    let mut path: Vec<String> = error.path().iter().filter_map(segment).collect();
    let message = error.inner().to_string();
    let message = message.split(" at line ").next().unwrap_or_default();
    if let Some(key) = missing(message) {
        path.push(key);
        return Some((path, Msg::Required.into()));
    }
    (!path.is_empty()).then(|| (path, drf(message)))
}

/// A step of the path, as a key of the answer.
fn segment(segment: &Segment) -> Option<String> {
    match segment {
        Segment::Seq { index } => Some(index.to_string()),
        Segment::Map { key } => Some(key.clone()),
        Segment::Enum { variant } => Some(variant.clone()),
        Segment::Unknown => None,
    }
}

/// `missing field `x``: the key `x`.
fn missing(message: &str) -> Option<String> {
    let rest = message.strip_prefix("missing field `")?;
    Some(rest.strip_suffix('`')?.to_owned())
}

/// What the type itself says for the client, when `message` is that
/// ([`zeste_query::FOR_THE_CLIENT`]), as a sentence.
pub(super) fn for_the_client(message: &str) -> Option<String> {
    let at = message.find(zeste_query::FOR_THE_CLIENT)?;
    let said = &message[at + zeste_query::FOR_THE_CLIENT.len()..];
    Some(sentence(
        said.rsplit_once(" at line ").map_or(said, |s| s.0),
    ))
}

/// DRF's message for serde's `message`, a date's format, the type's own
/// for the client, or serde's made a sentence.
fn drf(message: &str) -> Message {
    if let Some(date) = crate::dates::refused(message) {
        return date.into();
    }
    if let Some(said) = for_the_client(message) {
        return said.into();
    }
    if let Some(rest) = message.strip_prefix("invalid type: ")
        && let Some((got, expected)) = rest.split_once(", expected ")
        && let Some(sentence) = wrong_type(got, expected)
    {
        return sentence.into();
    }
    if let Some(rest) = message.strip_prefix("unknown variant `")
        && let Some((value, _)) = rest.split_once('`')
    {
        let value = value.to_owned();
        return Msg::NotAChoice { value }.into();
    }
    sentence(message).into()
}

/// A value of another type than `expected`: DRF's message for it.
fn wrong_type(got: &str, expected: &str) -> Option<Msg> {
    const INTEGERS: [&str; 9] = [
        "i8",
        "i16",
        "i32",
        "i64",
        "u8",
        "u16",
        "u32",
        "u64",
        "an integer",
    ];
    Some(match expected {
        e if INTEGERS.contains(&e) => Msg::Integer,
        "f32" | "f64" | "a number" => Msg::Number,
        "a boolean" => Msg::Boolean,
        "a string" | "a character" => Msg::NotAString,
        e if e.starts_with("a sequence") => Msg::List {
            kind: python_type(got).to_owned(),
        },
        e if e.starts_with("a map") || e.starts_with("struct ") => Msg::Dictionary {
            kind: python_type(got).to_owned(),
        },
        _ => return None,
    })
}

/// What Python calls the JSON value serde got (`string "x"`: `str`).
fn python_type(got: &str) -> &'static str {
    match got.split_whitespace().next().unwrap_or_default() {
        "string" => "str",
        "integer" => "int",
        "floating" => "float",
        "boolean" => "bool",
        "map" => "dict",
        "sequence" => "list",
        "null" => "NoneType",
        _ => "value",
    }
}

/// serde's message, capitalised and ended with a period.
fn sentence(message: &str) -> String {
    let mut chars = message.chars();
    let first: String = chars
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default();
    let rest: String = chars.collect();
    match rest.ends_with('.') {
        true => format!("{first}{rest}"),
        false => format!("{first}{rest}."),
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::located;

    #[derive(Debug, Deserialize)]
    #[allow(dead_code)]
    struct Stats {
        lines: i64,
        storages: Vec<i64>,
        open: bool,
    }

    fn told(value: serde_json::Value) -> Option<(Vec<String>, String)> {
        let error = serde_path_to_error::deserialize::<_, Stats>(&value).unwrap_err();
        located(&error).map(|(path, message)| (path, message.to_string()))
    }

    #[test]
    fn a_mistake_says_its_place_in_drf_s_words() {
        let at = |path: &[&str], message: &str| {
            Some((
                path.iter().map(|s| s.to_string()).collect(),
                message.to_owned(),
            ))
        };
        use serde_json::json;
        assert_eq!(
            told(json!({"lines": "a lot", "storages": [], "open": true})),
            at(&["lines"], "A valid integer is required.")
        );
        assert_eq!(
            told(json!({"lines": 1, "storages": [3, "x"], "open": true})),
            at(&["storages", "1"], "A valid integer is required.")
        );
        assert_eq!(
            told(json!({"lines": 1, "storages": "x", "open": true})),
            at(
                &["storages"],
                "Expected a list of items but got type \"str\"."
            )
        );
        assert_eq!(
            told(json!({"lines": 1, "storages": [], "open": 3})),
            at(&["open"], "Must be a valid boolean.")
        );
        assert_eq!(
            told(json!({"lines": 1, "open": true})),
            at(&["storages"], "This field is required.")
        );
        // The field's value itself: its own message.
        assert_eq!(told(json!("x")), None);
    }

    /// A type that checks itself says why: its sentence, its mark left out.
    #[test]
    fn a_type_s_own_sentence_is_the_client_s() {
        let marked = format!(
            "{}the door is shut at line 3 column 2",
            zeste_query::FOR_THE_CLIENT
        );
        assert_eq!(super::drf(&marked).to_string(), "The door is shut.");
        assert_eq!(super::for_the_client("unknown field `x`"), None);
    }
}
