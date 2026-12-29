use super::*;
use serde_json::json;

#[test]
fn a_key_goes_out_and_comes_back() {
    assert_eq!(prefixed("stor", json!(10)), json!("stor_10"));
    assert_eq!(prefixed("note", json!("01ab")), json!("note_01ab"));
    assert_eq!(prefixed("stor", json!([1, 2])), json!(["stor_1", "stor_2"]));
    assert_eq!(prefixed("stor", Value::Null), Value::Null);
    assert_eq!(unprefixed("stor", &json!("stor_10"), true), Ok(json!(10)));
    assert_eq!(
        unprefixed("note", &json!("note_01ab"), false),
        Ok(json!("01ab"))
    );
    assert!(unprefixed("stor", &json!("prod_10"), true).is_err());
    assert!(unprefixed("stor", &json!(10), true).is_err());
    assert!(unprefixed("stor", &json!("stor_x"), true).is_err());
    assert_eq!(strip("stor", "stor_10"), Some("10"));
    assert_eq!(strip("stor", "store_10"), None);
}
