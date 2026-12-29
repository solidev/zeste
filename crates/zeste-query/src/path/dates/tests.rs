//! The SQL of the parts of dates, their truncations, a zone.

use jiff::civil::{Date, DateTime};
use jiff::tz::{self, TimeZone};

use super::Unit;
use crate::func;
use crate::path::{Null, Typed};
use crate::query::Query;
use crate::testing::{Journey, Station, Stop, sql};

/// What a query of journeys selecting `value` writes before `FROM`.
fn selected<T, N: crate::path::Nullity>(value: Typed<T, N>) -> String {
    let text = sql(Query::<Journey>::new().select(value));
    let (columns, _) = text.split_once("\nFROM").expect("a FROM");
    columns.trim_start_matches("SELECT ").to_owned()
}

#[test]
fn the_parts_of_a_moment_are_read_at_utc() {
    let at = || Journey::departs_at();
    let utc = "(\"t0\".\"departs_at\" AT TIME ZONE 'UTC')";
    for (value, template) in [
        (at().year(), "EXTRACT(YEAR FROM {})"),
        (at().iso_year(), "EXTRACT(ISOYEAR FROM {})"),
        (at().quarter(), "EXTRACT(QUARTER FROM {})"),
        (at().month(), "EXTRACT(MONTH FROM {})"),
        (at().week(), "EXTRACT(WEEK FROM {})"),
        (at().day(), "EXTRACT(DAY FROM {})"),
        (at().week_day(), "(EXTRACT(DOW FROM {}) + 1)"),
        (at().iso_week_day(), "EXTRACT(ISODOW FROM {})"),
        (at().hour(), "EXTRACT(HOUR FROM {})"),
        (at().minute(), "EXTRACT(MINUTE FROM {})"),
        (at().second(), "FLOOR(EXTRACT(SECOND FROM {}))"),
    ] {
        let expected = format!("CAST({} AS integer)", template.replace("{}", utc));
        assert_eq!(selected(value), expected);
    }
}

#[test]
fn a_zone_is_written_in_the_sql() {
    let night = Journey::departs_at()
        .in_zone(tz::get!("Europe/Paris"))
        .hour();
    assert_eq!(
        selected(night),
        "CAST(EXTRACT(HOUR FROM (\"t0\".\"departs_at\" AT TIME ZONE 'Europe/Paris')) AS integer)"
    );
    let local: Typed<DateTime> = Journey::departs_at().in_zone(TimeZone::UTC);
    assert_eq!(
        selected(local),
        "(\"t0\".\"departs_at\" AT TIME ZONE 'UTC')"
    );
}

#[test]
fn a_local_moment_is_read_as_it_is() {
    assert_eq!(
        selected(Journey::local().month()),
        "CAST(EXTRACT(MONTH FROM \"t0\".\"local\") AS integer)"
    );
    assert_eq!(
        selected(Journey::local().trunc(Unit::Hour)),
        "date_trunc('hour', \"t0\".\"local\")"
    );
}

#[test]
fn truncations_keep_the_type() {
    assert_eq!(
        selected(Journey::departs_at().trunc(Unit::Month)),
        "date_trunc('month', \"t0\".\"departs_at\", 'UTC')"
    );
    let day: Typed<Date> = Journey::departs_at().date();
    assert_eq!(
        selected(day),
        "CAST((\"t0\".\"departs_at\" AT TIME ZONE 'UTC') AS date)"
    );
}

#[test]
fn a_date_stays_a_date_and_keeps_its_nullity() {
    let first: Typed<Date, Null> = Station::opened().trunc(Unit::Year);
    let q = Query::<Station>::new().select((first, Station::opened().week_day()));
    assert_eq!(
        sql(q),
        "SELECT CAST(date_trunc('year', \"t0\".\"opened\") AS date), \
         CAST((EXTRACT(DOW FROM \"t0\".\"opened\") + 1) AS integer)\n\
         FROM \"station\" AS \"t0\""
    );
    let _: Typed<i32, Null> = Stop::arrives_at().hour();
}

/// A part is compared and grouped by like any expression: the grouping
/// by position, the filter with its parameter.
#[test]
fn lookups_are_chains() {
    let month = || Journey::departs_at().trunc(Unit::Month);
    let q = Query::<Journey>::new()
        .filter(Journey::departs_at().year().eq(2026) & Journey::departs_at().month().ge(6))
        .group_by(month())
        .select((month(), func::count()))
        .order_by([month().asc()]);
    assert_eq!(
        sql(q),
        "SELECT date_trunc('month', \"t0\".\"departs_at\", 'UTC'), COUNT(*)\n\
         FROM \"journey\" AS \"t0\"\n\
         WHERE CAST(EXTRACT(YEAR FROM (\"t0\".\"departs_at\" AT TIME ZONE 'UTC')) AS integer) = CAST($1 AS bigint) \
         AND CAST(EXTRACT(MONTH FROM (\"t0\".\"departs_at\" AT TIME ZONE 'UTC')) AS integer) >= CAST($2 AS bigint)\n\
         GROUP BY 1\n\
         ORDER BY 1\n-- [Int(2026), Int(6)]"
    );
}

#[test]
fn a_unit_is_read_from_its_name() {
    assert_eq!("quarter".parse::<Unit>(), Ok(Unit::Quarter));
    assert!("fortnight".parse::<Unit>().is_err());
    assert_eq!(Unit::Week.to_string(), "week");
}
