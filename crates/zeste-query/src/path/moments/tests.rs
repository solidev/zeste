//! The SQL and the types of the arithmetic of dates.

use jiff::{Timestamp, civil::Date};

use crate::interval::Interval;
use crate::path::{Null, Typed};
use crate::query::Query;
use crate::testing::{Journey, Station, Stop, sql};

fn selected<M: crate::Unscoped, T, N: crate::path::Nullity>(value: Typed<T, N>) -> String {
    let text = sql(Query::<M>::new().select(value));
    let (columns, rest) = text.split_once("\nFROM").expect("a FROM");
    let params = rest.split_once("\n-- ").map(|(_, p)| p).unwrap_or("");
    format!("{} {params}", columns.trim_start_matches("SELECT "))
        .trim_end()
        .to_owned()
}

#[test]
fn moments_and_intervals() {
    let length: Typed<Interval> = Journey::arrives_at() - Journey::departs_at();
    assert_eq!(
        selected::<Journey, _, _>(length.clone()),
        "(\"t0\".\"arrives_at\" - \"t0\".\"departs_at\")"
    );
    let later: Typed<Timestamp> = Journey::departs_at() + Interval::minutes(10);
    assert_eq!(
        selected::<Journey, _, _>(later),
        "(\"t0\".\"departs_at\" + CAST($1 AS interval)) [Interval(Interval(PT10M))]"
    );
    let earlier: Typed<Timestamp> = Journey::departs_at() - length.clone();
    let _ = earlier;
    let half: Typed<Interval> = length.clone() * 0.5;
    let _ = -half + length;
    let _: Typed<f64> = (Journey::arrives_at() - Journey::departs_at()).epoch();
    let late: Typed<Interval, Null> = Stop::arrives_at() - Journey::departs_at().outer();
    let _ = late;
}

#[test]
fn dates_and_days() {
    let week: Typed<Date, Null> = Station::opened() + 7;
    assert_eq!(
        selected::<Station, _, _>(week),
        "(\"t0\".\"opened\" + CAST($1 AS integer)) [Int(7)]"
    );
    let day: Date = "2026-01-01".parse().unwrap();
    let days: Typed<i32, Null> = Station::opened() - day;
    assert_eq!(
        selected::<Station, _, _>(days),
        "(\"t0\".\"opened\" - CAST($1 AS date)) [Date(2026-01-01)]"
    );
}
