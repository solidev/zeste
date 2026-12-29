use serde_json::json;

use super::*;

#[test]
fn a_cursor_reads_back() {
    let cursor = Cursor {
        ordering: "-date,name".to_owned(),
        values: vec![
            ('d', json!("2026-11-30")),
            ('t', json!(null)),
            ('i', json!(4512)),
        ],
        way: Way::Before,
    };
    let encoded = cursor.encode();
    assert!(
        !encoded.contains(['+', '/', '=']),
        "base64url, unpadded: {encoded}"
    );
    assert_eq!(Cursor::decode(&encoded), Some(cursor));
    for wrong in ["", "abc", "eyJ2IjpbXX0", "!!!"] {
        assert_eq!(Cursor::decode(wrong), None, "{wrong}");
    }
    assert_eq!(value_of('d', &json!("2026-13-01")), None);
    assert_eq!(value_of('i', &json!("12")), None);
    assert_eq!(value_of('?', &json!(1)), None);
    assert_eq!(value_of('i', &json!(null)), Some(Value::Null));
    // An enum's label, bound in its binary form (the label).
    assert_eq!(
        value_of('e', &json!("ok")),
        Some(Value::Binary(b"ok".to_vec()))
    );
    assert_eq!(value_of('e', &json!(3)), None);
}
