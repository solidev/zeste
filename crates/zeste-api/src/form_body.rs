//! A form posted to a page, read as an API's body: its fields made a JSON
//! object of texts, which an [`Input`](crate::input::Input) reads in a
//! form's way (`12` a number, an empty input not sent, a single ticked
//! checkbox a list of one).

use serde_json::{Map, Value};

use crate::auth::Ctx;

/// The field a form lists its checkboxes in
/// (`<input type="hidden" name="unchecked" value="lent">`): a browser sends
/// nothing for a checkbox left unticked, nor for a multi-select left empty,
/// so each one listed and not sent is `false`, or `[]` for a list.
pub const UNCHECKED: &str = "unchecked";

impl Ctx {
    /// The same context reading a form: an input reads its texts as their
    /// fields' types.
    pub fn reading_a_form(&self) -> Ctx {
        Ctx {
            form: true,
            ..self.clone()
        }
    }
}

/// The fields of a form as a body: a name sent once a text, several times
/// a list of texts; each field listed in [`UNCHECKED`] and not sent,
/// the JSON `false` an input reads as `false`, or `[]` for a list.
pub fn form_body(fields: &[(String, String)]) -> Value {
    let mut body = Map::new();
    for (name, value) in fields.iter().filter(|(name, _)| name != UNCHECKED) {
        push(&mut body, name, Value::String(value.clone()));
    }
    for (_, name) in fields.iter().filter(|(name, _)| name == UNCHECKED) {
        body.entry(name.clone()).or_insert(Value::Bool(false));
    }
    Value::Object(body)
}

/// `value` added to a form's `name`: the value when it is the first, a
/// list of every value sent from the second (`a=1&a=2`: `["1", "2"]`).
pub(crate) fn push(body: &mut Map<String, Value>, name: &str, value: Value) {
    match body.get_mut(name) {
        None => {
            body.insert(name.to_owned(), value);
        }
        Some(Value::Array(values)) => values.push(value),
        Some(first) => *first = Value::Array(vec![first.take(), value]),
    }
}

/// A urlencoded body (`application/x-www-form-urlencoded`, a browser's
/// form without files) as the body an input reads: [`form_body`].
pub fn urlencoded(bytes: &[u8]) -> Value {
    let pairs: Vec<(String, String)> = form_urlencoded::parse(bytes).into_owned().collect();
    form_body(&pairs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_form_as_a_body() {
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        let body = form_body(&[
            pair("title", "La Peste"),
            pair("tags", "a"),
            pair("tags", "b"),
            pair(UNCHECKED, "lent"),
            pair(UNCHECKED, "new"),
            pair("new", "true"),
        ]);
        assert_eq!(
            body,
            serde_json::json!({"title": "La Peste", "tags": ["a", "b"], "lent": false, "new": "true"})
        );
    }
}
