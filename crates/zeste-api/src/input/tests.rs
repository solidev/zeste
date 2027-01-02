use serde_json::json;

use super::*;

#[test]
fn required_null_and_wrong_types() {
    let body = json!({ "name": "x", "count": "many", "note": null, "tag": null });
    let mut r = Reader::new(&body, false).unwrap();
    assert_eq!(r.field::<String>("name", true), Some("x".to_owned()));
    assert_eq!(r.field::<i64>("count", true), None);
    assert_eq!(r.field::<String>("missing", true), None);
    assert_eq!(r.field::<String>("optional", false), None);
    assert_eq!(r.field::<String>("tag", false), None);
    assert_eq!(r.nullable::<String>("note"), Some(None));
    assert_eq!(r.nullable::<String>("absent"), None);
    let Err(ApiError::Validation(errors)) = r.finish() else {
        panic!("expected errors");
    };
    assert_eq!(
        serde_json::to_value(errors).unwrap(),
        json!({
            "count": ["Invalid value."],
            "missing": ["This field is required."],
            "tag": ["This field may not be null."],
        })
    );
}

#[test]
fn partial_does_not_require() {
    let body = json!({});
    let mut r = Reader::new(&body, true).unwrap();
    assert_eq!(r.field::<String>("name", true), None);
    assert!(r.finish().is_ok());
    assert!(Reader::new(&json!([1, 2]), false).is_err());
}

#[test]
fn a_date_refused_says_its_format() {
    use jiff::Timestamp;
    use jiff::civil::{Date, DateTime, Time};
    let body = json!({
        "day": "20260102", "at": "2026-01-02T08:00:00", "local": "2026-01-02T08:00:00+01:00",
        "opens": "8:00", "days": ["2026-01-02", "2026-1-3"], "closed": 3, "fine": "2026-01-02",
    });
    let mut r = Reader::new(&body, false).unwrap();
    assert_eq!(r.field::<Date>("day", true), None);
    assert_eq!(r.nullable::<Timestamp>("at"), None);
    assert_eq!(r.field::<DateTime>("local", true), None);
    assert_eq!(r.field::<Time>("opens", true), None);
    assert_eq!(r.field::<Vec<Date>>("days", true), None);
    assert_eq!(r.field::<Date>("closed", true), None);
    assert_eq!(
        r.field::<Date>("fine", true),
        Some(jiff::civil::date(2026, 1, 2))
    );
    let Err(ApiError::Validation(errors)) = r.finish() else {
        panic!("expected errors");
    };
    let day = "Expected a date as YYYY-MM-DD.";
    assert_eq!(
        serde_json::to_value(errors).unwrap(),
        json!({
            "day": [day],
            "at": ["Expected a moment with its offset, as YYYY-MM-DDTHH:MM:SSZ or …+01:00."],
            "local": [
                "Expected a date and time without an offset, as YYYY-MM-DDTHH:MM:SS."
            ],
            "opens": ["Expected a time as HH:MM or HH:MM:SS."],
            "days": [day],
            "closed": [day],
        })
    );
}

#[test]
fn a_date_in_an_action_s_body_is_refused_at_its_key() {
    #[derive(Debug, serde::Deserialize)]
    #[allow(dead_code)]
    struct Period {
        days: Vec<jiff::civil::Date>,
    }
    impl crate::openapi::JsonSchema for Period {
        fn schema(_: &mut crate::openapi::Components) -> Value {
            json!({ "type": "object" })
        }
    }
    assert!(body_as::<Period>(&json!({"days": ["2026-01-02"]})).is_ok());
    let Err(ApiError::Validation(errors)) = body_as::<Period>(&json!({"days": ["20260102"]}))
    else {
        panic!("expected errors");
    };
    assert_eq!(
        serde_json::to_value(errors).unwrap(),
        json!({"days": {"0": ["Expected a date as YYYY-MM-DD."]}})
    );
    // A body that is a date.
    let refused = body_as::<jiff::civil::Date>(&json!("20260102")).unwrap_err();
    assert!(matches!(refused, ApiError::BadRequest(m) if m == "Expected a date as YYYY-MM-DD."));
}
