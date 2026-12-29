//! The text of an array: quotes, backslashes, NULLs, empty, a NULL
//! array, non-ASCII, numbers.

use super::literal;
use crate::value::Value;

fn text(value: Value) -> Value {
    literal(&value).unwrap()
}

#[test]
fn texts_are_quoted_and_escaped() {
    let texts = Value::Array(vec![
        Value::Text("a".into()),
        Value::Text("b \"c\"".into()),
        Value::Text("back\\slash".into()),
        Value::Null,
        Value::Text("été, {x}".into()),
        Value::Text("NULL".into()),
    ]);
    assert_eq!(
        text(texts),
        Value::Text(r#"{"a","b \"c\"","back\\slash",NULL,"été, {x}","NULL"}"#.into())
    );
}

#[test]
fn empty_null_and_numbers() {
    assert_eq!(text(Value::TextArray(Vec::new())), Value::Text("{}".into()));
    assert_eq!(text(Value::Null), Value::Null);
    assert_eq!(
        text(Value::IntArray(vec![1, -2])),
        Value::Text(r#"{"1","-2"}"#.into())
    );
    assert_eq!(
        text(Value::Array(vec![
            Value::Float(f64::NAN),
            Value::Float(f64::INFINITY),
            Value::Bool(true),
        ])),
        Value::Text(r#"{"NaN","Infinity","t"}"#.into())
    );
}

#[test]
fn what_has_no_text_is_refused() {
    assert!(literal(&Value::Array(vec![Value::Binary(vec![1])])).is_err());
    assert!(literal(&Value::Int(1)).is_err());
}
