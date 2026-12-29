//! An array as PostgreSQL's text of it (`{"a","b \"c\"",NULL}`): what a
//! bulk write sends of an array column, one text per row, cast back by
//! the database. Every element is quoted, `\` and `"` escaped; a NULL is
//! `NULL`, bare; an empty array `{}`; a NULL array a NULL.

use crate::error::Error;
use crate::value::Value;

/// The text of an array value, or NULL.
pub(crate) fn literal(value: &Value) -> Result<Value, Error> {
    let elements: Vec<Option<String>> = match value {
        Value::Null => return Ok(Value::Null),
        Value::TextArray(texts) => texts.iter().cloned().map(Some).collect(),
        Value::IntArray(ints) => ints.iter().map(|i| Some(i.to_string())).collect(),
        Value::Array(items) => items.iter().map(element).collect::<Result<_, _>>()?,
        other => return Err(refused(other)),
    };
    let quoted: Vec<String> = elements
        .iter()
        .map(|element| match element {
            Some(text) => quoted(text),
            None => "NULL".to_owned(),
        })
        .collect();
    Ok(Value::Text(format!("{{{}}}", quoted.join(","))))
}

/// `"…"`, its `\` and `"` escaped.
fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        if matches!(c, '\\' | '"') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

/// One element as PostgreSQL reads it; `None` for NULL.
fn element(value: &Value) -> Result<Option<String>, Error> {
    Ok(Some(match value {
        Value::Null => return Ok(None),
        Value::Text(text) => text.clone(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => float(*f),
        Value::Bool(b) => (if *b { "t" } else { "f" }).to_owned(),
        Value::Uuid(u) => u.to_string(),
        Value::Date(d) => d.to_string(),
        Value::Timestamp(t) => t.to_string(),
        Value::LocalTimestamp(t) => t.strftime("%Y-%m-%d %H:%M:%S%.f").to_string(),
        Value::Time(t) => t.to_string(),
        Value::Interval(i) => i.to_string(),
        Value::Json(j) => j.to_string(),
        #[cfg(feature = "decimal")]
        Value::Decimal(d) => d.to_string(),
        other => return Err(refused(other)),
    }))
}

/// A float as PostgreSQL's text: its infinities and NaN by their names.
fn float(f: f64) -> String {
    match f {
        f if f.is_nan() => "NaN".to_owned(),
        f64::INFINITY => "Infinity".to_owned(),
        f64::NEG_INFINITY => "-Infinity".to_owned(),
        f => f.to_string(),
    }
}

/// What the bound on [`ArrayText`](crate::object::ArrayText) keeps out.
fn refused(value: &Value) -> Error {
    Error::Unsupported(format!(
        "a bulk write sends an array column as text, and cannot write {value:?} as one"
    ))
}

#[cfg(test)]
mod tests;
