use jiff::civil::{Date, DateTime, Time};
use serde::Deserialize;
use serde_json::{from_value, json};

use super::*;

const DATES: [&str; 3] = ["2026-01-02", "2024-02-29", "0001-01-01"];
const NOT_DATES: [&str; 13] = [
    "",
    "20260102",
    "2026-1-2",
    "26-01-02",
    "2026-01",
    "2026-02-30",
    "2026-13-01",
    "2026/01/02",
    "2026-W01-5",
    "-002026-01-02",
    " 2026-01-02",
    "2026-01-02T08:00:00",
    "2026-01-02T08:00:00+01:00",
];

const TIMES: [(&str, &str); 5] = [
    ("08:00", "08:00:00"),
    ("08:00:30", "08:00:30"),
    ("08:00:30.5", "08:00:30.5"),
    ("23:59:59.123456789", "23:59:59.123456789"),
    ("00:00", "00:00:00"),
];
const NOT_TIMES: [&str; 18] = [
    "",
    "08",
    "0800",
    "8:00",
    "08:0",
    "08:00:",
    "08:00:3",
    "24:00",
    "08:60",
    "08:00:60",
    "08:00:30.",
    "08:00:30,5",
    "08:00:30.1234567890",
    "08:00.5",
    "08:00Z",
    "08:00:30+01:00",
    "T08:00",
    "08:00 pm",
];

const DATE_TIMES: [(&str, &str); 4] = [
    ("2026-01-02T08:00:30", "2026-01-02T08:00:30"),
    ("2026-01-02 08:00:30", "2026-01-02T08:00:30"),
    ("2026-01-02T08:00", "2026-01-02T08:00:00"),
    ("2026-01-02T08:00:30.25", "2026-01-02T08:00:30.25"),
];
const NOT_DATE_TIMES: [&str; 11] = [
    "2026-01-02",
    "2026-01-02T",
    "2026-01-02T08",
    "2026-01-02t08:00:30",
    "2026-01-02  08:00:30",
    "20260102T080030",
    "2026-01-02T08:00:60",
    "2026-01-02T08:00:30Z",
    "2026-01-02T08:00:30+01:00",
    "2026-01-02T08:00:30-05:00",
    "2026-01-02T08:00:30[Europe/Paris]",
];

const MOMENTS: [(&str, &str); 7] = [
    ("2026-01-02T08:00:30Z", "2026-01-02T08:00:30Z"),
    ("2026-01-02 08:00:30Z", "2026-01-02T08:00:30Z"),
    ("2026-01-02T08:00Z", "2026-01-02T08:00:00Z"),
    ("2026-01-02T08:00:30+01:00", "2026-01-02T07:00:30Z"),
    ("2026-01-02T08:00-05:00", "2026-01-02T13:00:00Z"),
    ("2026-01-02T08:00:30.5+01:00", "2026-01-02T07:00:30.5Z"),
    ("2026-01-02T08:00:30+00:00", "2026-01-02T08:00:30Z"),
];
const NOT_MOMENTS: [&str; 13] = [
    "2026-01-02",
    "2026-01-02Z",
    "2026-01-02T08:00:30",
    "2026-01-02T08:00:30z",
    "2026-01-02T08:00:30+01",
    "2026-01-02T08:00:30+0100",
    "2026-01-02T08:00:30+01:00:00",
    "2026-01-02T08:00:30+24:00",
    "2026-01-02T08:00:30 01:00",
    "2026-01-02T08:00:30 +01:00",
    "2026-01-02T08:00:30+01:00[Europe/Paris]",
    "2026-01-02T08:00:30Z[UTC]",
    "2026-01-02T08:00:60Z",
];

/// `text` read each way a client's is: the public reader, a parameter's,
/// a body's; they agree. The value as jiff writes it, or the refusal.
fn every_way<T>(text: &str, read: fn(&str) -> Result<T, Msg>) -> Result<String, Msg>
where
    T: FromStr + std::fmt::Display + serde::de::DeserializeOwned,
{
    let read = read(text).map(|value| value.to_string());
    let parsed = parse::<T>(text).map(|value| value.to_string());
    assert_eq!(parsed.ok(), read.clone().ok(), "a parameter: {text:?}");
    let body: Result<T, serde_json::Error> = strict::deserialize(&json!(text));
    match (&read, body) {
        (Ok(value), Ok(body)) => assert_eq!(&body.to_string(), value),
        (Err(msg), Err(error)) => assert_eq!(error.to_string(), msg.english()),
        (_, body) => panic!("{text:?}: {read:?}, in a body {:?}", body.err()),
    }
    read
}

#[test]
fn a_date_is_its_ten_characters() {
    for text in DATES {
        assert_eq!(every_way(text, date), Ok(text.to_owned()));
    }
    for text in NOT_DATES {
        assert_eq!(every_way(text, date), Err(Msg::DateFormat), "{text:?}");
    }
}

#[test]
fn a_time_has_its_minutes_and_no_offset() {
    for (text, value) in TIMES {
        assert_eq!(every_way(text, time), Ok(value.to_owned()));
    }
    for text in NOT_TIMES {
        assert_eq!(every_way(text, time), Err(Msg::TimeFormat), "{text:?}");
    }
}

#[test]
fn a_local_date_and_time_has_no_offset() {
    for (text, value) in DATE_TIMES {
        assert_eq!(every_way(text, date_time), Ok(value.to_owned()));
    }
    for text in NOT_DATE_TIMES {
        let refused = Err(Msg::DateTimeFormat);
        assert_eq!(every_way(text, date_time), refused, "{text:?}");
    }
}

#[test]
fn a_moment_has_its_whole_offset() {
    for (text, value) in MOMENTS {
        assert_eq!(every_way(text, timestamp), Ok(value.to_owned()));
    }
    for text in NOT_MOMENTS {
        let refused = Err(Msg::TimestampFormat);
        assert_eq!(every_way(text, timestamp), refused, "{text:?}");
    }
}

/// What zeste writes is what it reads: jiff's text of each type.
#[test]
fn what_is_written_is_read() {
    let written = |text: &str| json!(text.parse::<Timestamp>().unwrap());
    for (moment, text) in [
        ("2026-01-02T08:00:00Z", "2026-01-02T08:00:00Z"),
        // The digits the fraction needs.
        ("2026-01-02T08:00:00.500Z", "2026-01-02T08:00:00.5Z"),
        ("2026-01-02T08:00:00.12Z", "2026-01-02T08:00:00.12Z"),
        ("2026-01-02T08:00:00.000001Z", "2026-01-02T08:00:00.000001Z"),
    ] {
        assert_eq!(written(moment), text);
        assert_eq!(timestamp(text).unwrap(), moment.parse().unwrap());
    }
    let at = jiff::civil::date(2026, 1, 2).at(8, 0, 30, 5_000);
    assert_eq!(date(json!(at.date()).as_str().unwrap()), Ok(at.date()));
    assert_eq!(time(json!(at.time()).as_str().unwrap()), Ok(at.time()));
    assert_eq!(date_time(json!(at).as_str().unwrap()), Ok(at));
}

/// Every place a type may hold a date.
#[derive(Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Held {
    day: Option<Date>,
    days: Vec<Date>,
    pair: Option<(Time, DateTime)>,
    by_day: std::collections::BTreeMap<Date, i64>,
    change: Option<Change>,
    inner: Option<Box<Held>>,
    wrapped: Option<Wrapped>,
}

#[derive(Debug, PartialEq, Deserialize)]
struct Wrapped(Date);

#[derive(Debug, PartialEq, Deserialize)]
enum Change {
    None,
    On(Date),
    Between(Date, Date),
    At { at: Timestamp },
}

fn held(value: serde_json::Value) -> Result<Held, String> {
    strict::deserialize(&value).map_err(|e: serde_json::Error| e.to_string())
}

#[test]
fn a_date_is_strict_however_deep() {
    for value in [
        json!({"day": "2026-01-02", "days": ["2026-01-02"], "change": "None"}),
        json!({"day": null, "pair": ["08:00", "2026-01-02T08:00"]}),
        json!({"by_day": {"2026-01-02": 1}, "wrapped": "2026-01-02"}),
        json!({"change": {"On": "2026-01-02"}, "inner": {"day": "2026-01-02"}}),
        json!({"change": {"Between": ["2026-01-02", "2026-01-03"]}}),
        json!({"change": {"At": {"at": "2026-01-02T08:00:00Z"}}}),
    ] {
        // The same value as jiff's own reading.
        assert_eq!(held(value.clone()), Ok(from_value(value).unwrap()));
    }
    let day = Msg::DateFormat.english();
    for value in [
        json!({"day": "20260102"}),
        json!({"days": ["2026-01-02", "20260102"]}),
        json!({"by_day": {"20260102": 1}}),
        json!({"wrapped": "20260102"}),
        json!({"change": {"On": "20260102"}}),
        json!({"change": {"Between": ["2026-01-02", "20260102"]}}),
        json!({"inner": {"inner": {"day": "20260102"}}}),
    ] {
        assert!(from_value::<Held>(value.clone()).is_ok(), "jiff reads it");
        assert_eq!(held(value.clone()), Err(day.to_string()), "{value}");
    }
    let refused = held(json!({"change": {"At": {"at": "2026-01-02T08:00+01"}}}));
    assert_eq!(refused, Err(Msg::TimestampFormat.english().to_string()));
}

/// A value that is no text says the format too, as the message does.
#[test]
fn a_value_that_is_no_text_says_the_format() {
    let error = held(json!({"day": 20260102})).unwrap_err();
    let said = "invalid type: integer `20260102`, expected a date as YYYY-MM-DD";
    assert_eq!(error, said);
    for format in Format::ALL {
        let sentence = format!("Expected {}.", format.expected());
        assert_eq!(format.message().english(), sentence);
    }
}

/// A type that reads its text itself keeps its format.
#[test]
fn a_format_of_an_application_s_own_is_kept() {
    fn french<'de, D: serde::Deserializer<'de>>(reader: D) -> Result<Date, D::Error> {
        struct French;
        impl serde::de::Visitor<'_> for French {
            type Value = Date;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("JJ/MM/AAAA")
            }
            fn visit_str<E: serde::de::Error>(self, text: &str) -> Result<Date, E> {
                Date::strptime("%d/%m/%Y", text).map_err(E::custom)
            }
        }
        reader.deserialize_str(French)
    }
    #[derive(Deserialize)]
    struct Sent {
        #[serde(deserialize_with = "french")]
        day: Date,
    }
    let value = json!({"day": "02/01/2026"});
    let sent: Result<Sent, serde_json::Error> = strict::deserialize(&value);
    assert_eq!(sent.unwrap().day, jiff::civil::date(2026, 1, 2));
}

/// serde buffers these: jiff's reading, unless the field asks (the
/// module's documentation, the book).
#[test]
fn what_serde_buffers_asks_for_it() {
    #[derive(Deserialize)]
    #[serde(tag = "kind")]
    #[allow(dead_code)]
    enum Tagged {
        Loose {
            day: Date,
        },
        Strict {
            #[serde(with = "strict")]
            day: Date,
        },
    }
    let read = |kind: &str| {
        let value = json!({"kind": kind, "day": "20260102"});
        strict::deserialize::<Tagged, _>(&value).is_ok()
    };
    assert!(read("Loose"), "covered now: say so in the book");
    assert!(!read("Strict"));
}

#[test]
fn rfc_3339_only() {
    let read = |text: &str| rfc3339(text).map(|at| at.to_string());
    for (text, at) in [
        ("2026-01-02T08:00:00Z", "2026-01-02T08:00:00Z"),
        ("2026-01-02 08:00:00z", "2026-01-02T08:00:00Z"),
        ("2026-01-02T08:00:00.25+01:00", "2026-01-02T07:00:00.25Z"),
    ] {
        assert_eq!(read(text).as_deref(), Some(at));
    }
    for other in [
        "2026-01-02",
        "2026-01-02T08:00Z",
        "2026-01-02T08:00:00",
        "2026-01-02T08:00:00+01",
        "2026-01-02T08:00:00+0100",
        "2026-01-02T08:00:00+01:00[Europe/Paris]",
        "un texte plus long que la date",
    ] {
        assert_eq!(read(other), None, "{other}");
    }
}
