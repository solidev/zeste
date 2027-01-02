//! Keys sent with their model's prefix (`#[model(prefix = "stor")]`): a
//! storage's key 10 goes out as `"stor_10"`, and only `"stor_10"` is read
//! where a storage is meant. A key given for the wrong model (`"prod_10"`)
//! is refused in words rather than taken for another row.

#[cfg(test)]
mod tests;

use serde_json::Value;

/// The key `sent` without its prefix, when it has this one: `stor_10` is
/// `10` for `stor`.
pub fn strip<'a>(prefix: &str, sent: &'a str) -> Option<&'a str> {
    sent.strip_prefix(prefix)?.strip_prefix('_')
}

/// A key as an answer sends it: `10` becomes `"stor_10"`, a list each of
/// its keys, a null stays null.
pub fn prefixed(prefix: &str, value: Value) -> Value {
    match value {
        Value::Number(n) => Value::String(format!("{prefix}_{n}")),
        Value::String(s) => Value::String(format!("{prefix}_{s}")),
        Value::Array(items) => {
            Value::Array(items.into_iter().map(|v| prefixed(prefix, v)).collect())
        }
        other => other,
    }
}

/// A key as a body sends it, read back: `"stor_10"` is `10` (a number,
/// when the key is an integer), a list each of its keys. What has not
/// the prefix is the message to answer on the field.
pub fn unprefixed(prefix: &str, value: &Value, integer: bool) -> Result<Value, crate::Message> {
    let refused = |sent: &Value| {
        let (prefix, sent) = (prefix.to_owned(), sent.to_string());
        crate::Message::from(crate::Msg::KeyPrefixNot { prefix, sent })
    };
    match value {
        Value::Null => Ok(Value::Null),
        Value::Array(items) => items
            .iter()
            .map(|v| unprefixed(prefix, v, integer))
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array),
        Value::String(sent) => {
            let key = strip(prefix, sent).ok_or_else(|| refused(value))?;
            match integer {
                true => key
                    .parse::<i64>()
                    .map(Value::from)
                    .map_err(|_| refused(value)),
                false => Ok(Value::String(key.to_owned())),
            }
        }
        other => Err(refused(other)),
    }
}

/// What a serializer's field of a key sends: its value with the prefix.
pub struct Prefixed<'a, T>(pub &'static str, pub &'a T);

impl<T: serde::Serialize> serde::Serialize for Prefixed<'_, T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let value = serde_json::to_value(self.1).map_err(serde::ser::Error::custom)?;
        serde::Serialize::serialize(&prefixed(self.0, value), serializer)
    }
}

/// A value of an answer read back as `T` (an output's `Deserialize`): a
/// key sent with its model's prefix (`"stor_10"`) is read without it, as
/// the integer or the text it was.
pub fn read_back<'de, T: serde::Deserialize<'de>>(
    prefix: Option<&str>,
    value: Value,
) -> Result<T, String> {
    let value = match prefix {
        None => value,
        Some(prefix) => match unprefixed(prefix, &value, true) {
            Ok(integer) => match T::deserialize(integer) {
                Ok(read) => return Ok(read),
                Err(_) => unprefixed(prefix, &value, false).map_err(|m| m.to_string())?,
            },
            Err(_) => unprefixed(prefix, &value, false).map_err(|m| m.to_string())?,
        },
    };
    T::deserialize(value).map_err(|error| error.to_string())
}

/// The same, in place of `key`, the schema of the key without it: its
/// table kept.
pub fn schema_of(prefix: &str, key: &Value) -> Value {
    let mut out = schema(prefix);
    let marks = [key, &key["items"]];
    if let Some(table) = marks.iter().find_map(|k| k.get(zeste_query::KEY_TABLE)) {
        out[zeste_query::KEY_TABLE] = table.clone();
    }
    out
}

/// The JSON schema of a key sent with `prefix`.
pub fn schema(prefix: &str) -> Value {
    serde_json::json!({
        "type": "string",
        "pattern": format!("^{prefix}_"),
        "description": format!("A key, `{prefix}_` and the key."),
    })
}
