//! A form's values are texts: how an input reads them as its fields' types.
//! One text: `12` a number, `true` a boolean, `3` the list `[3]` (a single
//! checkbox ticked). A list of texts (a name sent several times): each text
//! read the same way. The keys of a many-to-many are decoded once, before
//! the input reads them and before the database is asked whether they
//! exist, so both see the same keys and no text reaches the database as a
//! key.

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use super::ForeignKey;
use crate::Msg;
use crate::dates::{self, strict};

/// A form's value read as a `T`: `None` when it is no text nor list of
/// texts (read as JSON then), an error, what the client is told, when it
/// does not read.
pub(super) fn read<T: DeserializeOwned>(value: &Value) -> Option<Result<T, Msg>> {
    match value {
        Value::String(text) => Some(from_form_text(text)),
        Value::Array(texts) if texts.iter().all(Value::is_string) => Some(from_form_texts(texts)),
        // A field listed in `unchecked` and not sent: an empty list.
        Value::Bool(false) => strict::from_value(&Value::Array(Vec::new())).ok().map(Ok),
        _ => None,
    }
}

/// A form's text read as a `T`: `12` a number, `true` a boolean; one
/// value of a list (a single checkbox ticked: `3` for `[3]`, `fr` for
/// `["fr"]`).
fn from_form_text<T: DeserializeOwned>(text: &str) -> Result<T, Msg> {
    let itself = Value::String(text.into());
    let one = Value::Array(vec![itself.clone()]);
    strict::from_str(text)
        .or_else(|_| strict::from_value(&one))
        .or_else(|_| strict::from_str(&format!("[{text}]")))
        .map_err(|_| {
            // A date that has not its format, as itself or in a list.
            let date = |value| dates::refused(&strict::from_value::<T>(value).err()?.to_string());
            date(&itself).or_else(|| date(&one)).unwrap_or(Msg::Invalid)
        })
}

/// A form's list of texts read as a `T`, each text read as JSON when it
/// is (`"3"` the number 3), kept as a text otherwise (`"fr"`).
fn from_form_texts<T: DeserializeOwned>(texts: &[Value]) -> Result<T, Msg> {
    let values = texts.iter().map(text_value).collect();
    strict::from_value(&Value::Array(values))
        .map_err(|error| dates::refused(&error.to_string()).unwrap_or(Msg::Invalid))
}

/// The body with each many-to-many's keys decoded: a text (`"[1, 2]"`,
/// `"1,2"`, `"1"`) becomes a list, a list of texts a list of keys.
pub(super) fn decoded_keys(body: &Value, keys: &[ForeignKey]) -> Value {
    let mut body = body.clone();
    if let Value::Object(fields) = &mut body {
        for key in keys.iter().filter(|key| key.many) {
            decode_field(fields, key.field);
        }
    }
    body
}

/// One many-to-many field of the body, decoded in place.
fn decode_field(fields: &mut Map<String, Value>, field: &str) {
    let decoded = match fields.get(field) {
        // An empty input is not sent, as for any other field.
        Some(Value::String(text)) if text.is_empty() => return,
        Some(Value::String(text)) => key_list(text),
        Some(Value::Array(items)) => items.iter().map(text_value).collect(),
        // Listed in `unchecked`, nothing selected: no key.
        Some(Value::Bool(false)) => Vec::new(),
        _ => return,
    };
    fields.insert(field.to_owned(), Value::Array(decoded));
}

/// A text sent for a list of keys: a JSON list (`[1, 2]`), one key
/// (`1`), or keys separated by commas (`1,2`).
fn key_list(text: &str) -> Vec<Value> {
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Array(items)) => items,
        Ok(one @ (Value::Number(_) | Value::String(_))) => vec![one],
        _ => text
            .split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(|item| text_value(&Value::String(item.to_owned())))
            .collect(),
    }
}

/// A text read as JSON when it is a number or a boolean, kept otherwise.
fn text_value(value: &Value) -> Value {
    match value.as_str().map(serde_json::from_str::<Value>) {
        Some(Ok(read @ (Value::Number(_) | Value::Bool(_)))) => read,
        _ => value.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ARTICLES: ForeignKey = ForeignKey {
        field: "articles",
        table: "article",
        pk: "id",
        sql_type: "bigint",
        many: true,
    };

    fn decoded(value: Value) -> Value {
        decoded_keys(&json!({ "articles": value }), &[ARTICLES])["articles"].clone()
    }

    #[test]
    fn a_many_to_many_sent_as_text_is_a_list_of_keys() {
        assert_eq!(decoded(json!("[1, 2]")), json!([1, 2]));
        assert_eq!(decoded(json!("1")), json!([1]));
        assert_eq!(decoded(json!("1, 2")), json!([1, 2]));
        assert_eq!(decoded(json!("")), json!(""), "not sent");
        assert_eq!(decoded(json!(["1", "2"])), json!([1, 2]));
        assert_eq!(decoded(json!([3])), json!([3]));
        assert_eq!(decoded(json!(false)), json!([]), "unchecked");
        let uuid = "6f1c5b0e-0d6b-4b3e-9f57-6c1a2a3b4c5d";
        assert_eq!(decoded(json!(uuid)), json!([uuid]));
        // Not a key: left for the input to refuse, never a 500.
        assert_eq!(decoded(json!("[x")), json!(["[x"]));
    }

    #[test]
    fn a_list_of_texts_is_read_as_its_type() {
        assert_eq!(read::<Vec<i64>>(&json!(["1", "2"])), Some(Ok(vec![1, 2])));
        assert_eq!(
            read::<Vec<i64>>(&json!(["1", "x"])),
            Some(Err(Msg::Invalid))
        );
        assert_eq!(read::<Vec<i64>>(&json!("[1]")), Some(Ok(vec![1])));
        assert_eq!(read::<Vec<i64>>(&json!("1,2")), Some(Ok(vec![1, 2])));
        assert_eq!(read::<Vec<i64>>(&json!([1, "2"])), None, "not a form's");
        assert_eq!(
            read::<Vec<i64>>(&json!(false)),
            Some(Ok(vec![])),
            "unchecked"
        );
    }

    #[test]
    fn a_date_s_text_has_its_format() {
        use jiff::civil::{Date, DateTime};
        let day = jiff::civil::date(2026, 1, 2);
        assert_eq!(read::<Vec<Date>>(&json!("2026-01-02")), Some(Ok(vec![day])));
        let refused = Some(Err(Msg::DateFormat));
        assert_eq!(read::<Date>(&json!("20260102")), refused);
        let refused = Some(Err(Msg::DateFormat));
        assert_eq!(read::<Vec<Date>>(&json!("20260102")), refused);
        assert_eq!(read::<Vec<Date>>(&json!(["2026-01-02", "x"])), refused);
        let refused = Some(Err(Msg::DateTimeFormat));
        assert_eq!(read::<DateTime>(&json!("2026-01-02T08:00Z")), refused);
    }
}
