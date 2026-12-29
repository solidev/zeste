use serde::{Deserialize, Serialize};

use crate::json::Json;
use crate::value::{ToValue, Value};

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct Stats {
    lines: i64,
    storages: Vec<i64>,
}

#[test]
fn a_json_is_written_and_sent_as_what_it_holds() {
    let stats = Json(Stats {
        lines: 3,
        storages: vec![12],
    });
    assert_eq!(
        serde_json::to_string(&stats).unwrap(),
        r#"{"lines":3,"storages":[12]}"#
    );
    assert_eq!(
        stats.to_value(),
        Value::Json(serde_json::json!({"lines": 3, "storages": [12]}))
    );
    let any: Json = serde_json::from_str(r#"{"kind": "a"}"#).unwrap();
    assert_eq!(any["kind"], "a");
}

#[cfg(feature = "postgres")]
#[test]
fn a_jsonb_is_read_as_its_type_and_a_mistake_says_where() {
    use postgres_types::{FromSql, Type};
    let read = |text: &str| {
        let mut raw = vec![1u8];
        raw.extend_from_slice(text.as_bytes());
        Json::<Stats>::from_sql(&Type::JSONB, &raw).map_err(|e| e.to_string())
    };
    assert_eq!(read(r#"{"lines": 2, "storages": []}"#).unwrap().lines, 2);
    let error = read(r#"{"lines": 2, "storages": [1, "x"]}"#).unwrap_err();
    assert!(error.contains("at `storages[1]`"), "{error}");
    assert!(
        error.contains("zeste_query::json::tests::column::Stats"),
        "{error}"
    );
}
