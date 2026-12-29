//! The SQL of `first`, `last`, `latest` and `earliest`'s queries.

use crate::query::Query;
use crate::testing::{Station, Stop, sql};

/// What follows `FROM "station" AS "t0"`.
fn tail<M: crate::meta::Model>(query: Query<M>, table: &str) -> String {
    let text = sql(query);
    let from = format!("FROM \"{table}\" AS \"t0\"\n");
    text.split_once(&from).expect("one table").1.to_owned()
}

#[test]
fn first_orders_by_the_key_when_the_query_has_no_order() {
    let first = Query::<Station>::new().for_first();
    assert_eq!(tail(first, "station"), "ORDER BY \"t0\".\"id\"\nLIMIT 1");
}

#[test]
fn first_keeps_the_query_s_order() {
    let first = Query::<Station>::new()
        .order_by([Station::name().desc()])
        .for_first();
    assert_eq!(
        tail(first, "station"),
        "ORDER BY \"t0\".\"name\" DESC\nLIMIT 1"
    );
}

#[test]
fn last_reverses_the_order_or_the_key() {
    let last = Query::<Station>::new().for_last();
    assert_eq!(
        tail(last, "station"),
        "ORDER BY \"t0\".\"id\" DESC\nLIMIT 1"
    );
    let last = Query::<Station>::new()
        .order_by([Station::city().asc(), Station::name().desc()])
        .for_last();
    assert_eq!(
        tail(last, "station"),
        "ORDER BY \"t0\".\"city\" DESC, \"t0\".\"name\"\nLIMIT 1"
    );
}

#[test]
fn last_flips_nulls_said_in_words() {
    let last = Query::<Stop>::new()
        .order_by([Stop::arrives_at().asc().nulls_explicit()])
        .for_last();
    let first = Query::<Stop>::new()
        .order_by([Stop::arrives_at().asc().nulls_explicit()])
        .for_first();
    assert_eq!(
        tail(first, "stop"),
        "ORDER BY \"t0\".\"arrives_at\" NULLS LAST\nLIMIT 1"
    );
    assert_eq!(
        tail(last, "stop"),
        "ORDER BY \"t0\".\"arrives_at\" DESC NULLS FIRST\nLIMIT 1"
    );
}

#[test]
fn latest_puts_nulls_last_and_replaces_the_order() {
    let latest = Query::<Stop>::new()
        .order_by([Stop::rank().asc()])
        .for_extreme(Stop::arrives_at(), true);
    assert_eq!(
        tail(latest, "stop"),
        "ORDER BY \"t0\".\"arrives_at\" DESC NULLS LAST\nLIMIT 1"
    );
    let earliest = Query::<Stop>::new().for_extreme((Stop::arrives_at(), Stop::rank()), false);
    assert_eq!(
        tail(earliest, "stop"),
        "ORDER BY \"t0\".\"arrives_at\", \"t0\".\"rank\"\nLIMIT 1"
    );
    let latest = Query::<Station>::new().for_extreme(Station::name(), true);
    assert_eq!(
        tail(latest, "station"),
        "ORDER BY \"t0\".\"name\" DESC\nLIMIT 1"
    );
}

#[test]
fn nulls_last_and_first_are_written_both_ways() {
    let order = |item| tail(Query::<Stop>::new().order_by([item]), "stop");
    assert_eq!(
        order(Stop::arrives_at().asc().nulls_last()),
        "ORDER BY \"t0\".\"arrives_at\" NULLS LAST"
    );
    assert_eq!(
        order(Stop::arrives_at().desc().nulls_last()),
        "ORDER BY \"t0\".\"arrives_at\" DESC NULLS LAST"
    );
    assert_eq!(
        order(Stop::arrives_at().desc().nulls_first()),
        "ORDER BY \"t0\".\"arrives_at\" DESC NULLS FIRST"
    );
}
