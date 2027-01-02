//! A client's dates through the derives, with nothing written for it: each
//! type read in its one format, by an input and by the keys of a typed
//! JSON column.

use jiff::Timestamp;
use jiff::civil::{Date, DateTime, Time};
use serde_json::{Value, json};
use zeste::Input as _;
use zeste::api::ApiError;
use zeste::prelude::*;

#[zeste::json]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Season {
    pub first: Option<Date>,
    #[serde(default)]
    pub closed: Vec<Date>,
}

#[derive(Debug, Clone, Model)]
#[model(table = "dt_visit")]
pub struct Visit {
    pub id: VisitId,
    pub day: Date,
    pub opens_at: Option<Time>,
    pub local: DateTime,
    pub starts_at: Timestamp,
    #[column(default = Json::default(), db_default = "'{}'::jsonb")]
    pub season: Json<Season>,
}

#[zeste::input(model = Visit, fields = all)]
pub struct VisitIn {
    /// Read, not a column.
    #[input(skip, optional)]
    pub others: Option<Vec<Date>>,
}

const DAY: &str = "Expected a date as YYYY-MM-DD.";
const TIME: &str = "Expected a time as HH:MM or HH:MM:SS.";
const LOCAL: &str = "Expected a date and time without an offset, as YYYY-MM-DDTHH:MM:SS.";
const MOMENT: &str = "Expected a moment with its offset, as YYYY-MM-DDTHH:MM:SSZ or …+01:00.";

#[test]
fn an_input_reads_what_zeste_writes() {
    let body = json!({
        "day": "2026-01-02", "opens_at": "08:00", "local": "2026-01-02 08:00:30.5",
        "starts_at": "2026-01-02T08:00:00+01:00", "others": ["2026-01-03"],
        "season": {"first": "2026-01-02", "closed": ["2026-05-01"]},
    });
    let visit = VisitIn::parse(&body, false).unwrap();
    let day = jiff::civil::date(2026, 1, 2);
    assert_eq!(visit.day, Some(day));
    assert_eq!(visit.opens_at, Some(Some(day.at(8, 0, 0, 0).time())));
    assert_eq!(visit.local, Some(day.at(8, 0, 30, 500_000_000)));
    assert_eq!(visit.starts_at.unwrap().to_string(), "2026-01-02T07:00:00Z");
    assert_eq!(visit.others.unwrap(), [jiff::civil::date(2026, 1, 3)]);
    assert_eq!(visit.season.unwrap().first, Some(day));
}

/// Each of these texts jiff reads.
#[test]
fn an_input_refuses_what_jiff_would_guess() {
    let body = json!({
        "day": "2026-01-02T08:00:00", "opens_at": "08",
        "local": "2026-01-02T08:00:00+01:00", "starts_at": "2026-01-02T08:00:00+01",
        "others": ["2026-01-03", "20260104"],
        "season": {"first": "20260102", "closed": ["2026-05-01", "20260502"]},
    });
    let Err(ApiError::Validation(errors)) = VisitIn::parse(&body, false) else {
        panic!("expected validation errors");
    };
    let expected: Value = json!({
        "day": [DAY], "opens_at": [TIME], "local": [LOCAL], "starts_at": [MOMENT],
        "others": [DAY],
        // Where serde stopped: the first key.
        "season": {"first": [DAY]},
    });
    assert_eq!(serde_json::to_value(errors).unwrap(), expected);
    let season = json!({"season": {"closed": ["2026-05-01", "20260502"]}});
    let Err(ApiError::Validation(errors)) = VisitIn::parse(&season, true) else {
        panic!("expected validation errors");
    };
    assert_eq!(
        serde_json::to_value(errors).unwrap(),
        json!({"season": {"closed": {"1": [DAY]}}})
    );
}

#[derive(Debug, Default, zeste::FilterSet)]
#[filterset(model = Visit)]
pub struct VisitFilters {
    #[filter(path = Visit::day())]
    pub day: Option<Date>,
    #[filter(path = Visit::day(), lookup = in)]
    pub day_in: Option<Vec<Date>>,
    #[filter(path = Visit::starts_at(), lookup = ge)]
    pub starts_at_ge: Option<Timestamp>,
    #[filter(path = Visit::local(), lookup = lt)]
    pub local_lt: Option<DateTime>,
    #[filter(path = Visit::opens_at(), lookup = ge)]
    pub opens_at_ge: Option<Time>,
    /// A part of a date.
    #[filter(path = Visit::starts_at().date())]
    pub on: Option<Date>,
    /// A key of the JSON column.
    #[filter(path = Visit::season().first())]
    pub first: Option<Date>,
    /// By another name than the type's.
    #[filter(method = since)]
    pub since: Option<Day>,
}

type Day = Date;

fn since(query: Query<Visit>, day: Date) -> Query<Visit> {
    query.filter(Visit::day().ge(day))
}

/// The errors of a query string's filters.
fn filtered(query: &str) -> Value {
    use zeste::api::FilterSet as _;
    let params = zeste::api::QueryParams::parse(query);
    let mut parser = zeste::__private::raw_parser(&params);
    let _ = VisitFilters::parse(&mut parser);
    match parser.finish() {
        Ok(()) => Value::Null,
        Err(ApiError::Validation(errors)) => serde_json::to_value(errors).unwrap(),
        Err(other) => panic!("{other}"),
    }
}

#[test]
fn a_filter_and_its_lookups_read_one_format() {
    let fine = "day=2026-01-02&day_in=2026-01-02,2026-01-03&starts_at_ge=2026-01-02T08:00Z\
                &local_lt=2026-01-02+08:00&opens_at_ge=08:00&on=2026-01-02&first=2026-01-02\
                &since=2026-01-02";
    assert_eq!(filtered(fine), Value::Null);
    let guessed = "day=20260102&day_in=2026-01-02,20260103&starts_at_ge=2026-01-02T08:00%2B01\
                   &local_lt=2026-01-02&opens_at_ge=08&on=2026-01-02T08:00:00&first=20260102\
                   &since=20260102";
    assert_eq!(
        filtered(guessed),
        json!({
            "day": [DAY],
            "day_in": ["Expected a comma-separated list of dates, each as YYYY-MM-DD."],
            "starts_at_ge": [MOMENT], "local_lt": [LOCAL], "opens_at_ge": [TIME],
            "on": [DAY], "first": [DAY], "since": [DAY],
        })
    );
}

/// An action's body with a tagged enum, which serde keeps aside: its date
/// asks for the strict reading (the book's example).
#[test]
fn a_date_of_a_tagged_enum_asks_for_it() {
    #[derive(Debug, PartialEq, serde::Deserialize, zeste::JsonSchema)]
    #[serde(tag = "kind")]
    enum Change {
        Moved {
            #[serde(with = "zeste::api::dates::strict")]
            #[schema(as = Date)]
            day: Date,
        },
    }
    let read = |day: &str| {
        let body = json!({"kind": "Moved", "day": day});
        zeste::api::input::body_as::<Change>(&body)
    };
    let day = jiff::civil::date(2026, 1, 2);
    assert_eq!(read("2026-01-02").unwrap(), Change::Moved { day });
    let refused = read("20260102").unwrap_err();
    assert!(matches!(refused, ApiError::BadRequest(message) if message == DAY));
}
