use super::*;

#[test]
fn last_value_wins_and_empty_is_ignored() {
    let p = QueryParams::parse("a=1&a=2&b=&c=x%20y");
    assert_eq!(p.get("a"), Some("2"));
    assert_eq!(p.get("b"), Some(""));
    assert_eq!(p.value("b"), None);
    assert_eq!(p.value("c"), Some("x y"));
    assert_eq!(p.get("missing"), None);
}

#[test]
fn typed_parsing_and_aliases() {
    let p = QueryParams::parse("resto=10,,11&ok=TRUE&maybe=perhaps&n=7&flags=a,%20b");
    let mut parser = Parser::new(&p);
    assert_eq!(
        parser.numbers::<i64>(&["restos", "resto"]),
        Some(vec![10, 11])
    );
    assert_eq!(parser.boolean(&["ok"]), Some(true));
    assert_eq!(parser.boolean(&["maybe"]), None);
    assert_eq!(parser.number::<i64>(&["n"]), Some(7));
    assert_eq!(parser.texts(&["flags"]), Some(vec!["a".into(), "b".into()]));
    assert_eq!(parser.text(&["missing"]), None);
    assert!(parser.finish().is_ok());
}

#[test]
fn errors_are_collected_per_parameter() {
    let p = QueryParams::parse("restos=1,x&n=abc&fine=3");
    let mut parser = Parser::new(&p);
    assert_eq!(parser.numbers::<i64>(&["restos"]), None);
    assert_eq!(parser.number::<i64>(&["n"]), None);
    assert_eq!(parser.number::<i64>(&["fine"]), Some(3));
    let Err(ApiError::Validation(errors)) = parser.finish() else {
        panic!("expected a validation error");
    };
    assert_eq!(errors.keys().collect::<Vec<_>>(), vec!["n", "restos"]);
}

#[test]
fn a_list_sent_repeated_reads_every_value() {
    let p = QueryParams::parse("ids=1&ids=2,3&ids=&tags=a&tags=b&n=1&n=2");
    let mut parser = Parser::new(&p);
    assert_eq!(parser.numbers::<i64>(&["ids"]), Some(vec![1, 2, 3]));
    assert_eq!(parser.texts(&["tags"]), Some(vec!["a".into(), "b".into()]));
    assert_eq!(parser.param::<Vec<i64>>(&["ids"]), Some(vec![1, 2, 3]));
    assert_eq!(parser.number::<i64>(&["n"]), Some(2), "one value: the last");
    assert!(parser.finish().is_ok());
}

#[test]
fn a_date_is_read_in_its_format_and_told_it() {
    use jiff::Timestamp;
    use jiff::civil::{Date, DateTime, Time};
    let p = QueryParams::parse(
        "day=20260102&days=2026-01-02,2026-1-3&at=2026-01-02T08:00:00%2B01&local=2026-01-02T08:00Z\
         &time=8:00&list=20260102&ok=2026-01-02,2026-01-03&since=2026-01-02T08:00:00%2B01:00",
    );
    let any = crate::Msg::EnterValue;
    let mut parser = Parser::new(&p);
    assert_eq!(
        parser
            .parsed_list::<Date>(&["ok"], any.clone())
            .map(|d| d.len()),
        Some(2)
    );
    assert_eq!(parser.required::<CommaList<Date>>("ok").unwrap().0.len(), 2);
    let since = parser.read::<Timestamp>("since").unwrap();
    assert_eq!(since.to_string(), "2026-01-02T07:00:00Z");
    assert_eq!(parser.parsed::<Date>(&["day"], any.clone()), None);
    assert_eq!(parser.parsed_list::<Date>(&["days"], any.clone()), None);
    assert_eq!(parser.read_as::<Timestamp>("at", any.clone()), None);
    assert_eq!(parser.required::<DateTime>("local"), None);
    assert_eq!(parser.read::<Time>("time"), None);
    assert_eq!(parser.read::<CommaList<Date>>("list"), None);
    let Err(ApiError::Validation(errors)) = parser.finish() else {
        panic!("expected a validation error");
    };
    let list = "Expected a comma-separated list of dates, each as YYYY-MM-DD.";
    assert_eq!(
        serde_json::to_value(errors).unwrap(),
        serde_json::json!({
            "day": ["Expected a date as YYYY-MM-DD."],
            "days": [list],
            "at": ["Expected a moment with its offset, as YYYY-MM-DDTHH:MM:SSZ or …+01:00."],
            "local": ["Expected a date and time without an offset, as YYYY-MM-DDTHH:MM:SS."],
            "time": ["Expected a time as HH:MM or HH:MM:SS."],
            "list": [list],
        })
    );
}
