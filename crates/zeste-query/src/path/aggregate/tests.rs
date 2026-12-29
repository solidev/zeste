//! The SQL of the aggregates of a query, with a filter.

use crate::func;
use crate::path::{Null, Typed};
use crate::query::Query;
use crate::testing::{Journey, Stop, Wagon, sql};

#[test]
fn an_aggregate_takes_a_filter() {
    let q = Query::<Wagon>::new()
        .group_by(Wagon::kind())
        .select((
            Wagon::kind(),
            func::count(),
            func::count().filter(Wagon::capacity().ge(10)),
            func::sum(Wagon::capacity())
                .filter(Wagon::capacity().lt(100))
                .filter(Wagon::kind().ne("x")),
        ))
        .having(func::count().filter(Wagon::capacity().ge(10)).ge(1));
    assert_eq!(
        sql(q),
        "SELECT \"t0\".\"kind\", COUNT(*), COUNT(*) FILTER (WHERE \"t0\".\"capacity\" >= CAST($1 AS bigint)), \
         CAST(SUM(\"t0\".\"capacity\") FILTER (WHERE \"t0\".\"capacity\" < CAST($2 AS bigint) AND \"t0\".\"kind\" <> $3) AS bigint)\n\
         FROM \"wagon\" AS \"t0\"\n\
         GROUP BY 1\n\
         HAVING COUNT(*) FILTER (WHERE \"t0\".\"capacity\" >= CAST($4 AS bigint)) >= CAST($5 AS bigint)\n\
         -- [Int(10), Int(100), Text(\"x\"), Int(10), Int(1)]"
    );
}

/// A filter through a relation to many is an `EXISTS`; through a key, a
/// join that stays `LEFT`.
#[test]
fn a_filter_through_relations() {
    let q = Query::<Journey>::new().select((
        func::count().filter(Journey::stops().any(Stop::rank().gt(2))),
        func::count().filter(Journey::diverted().col::<String>("city").eq("Paris")),
    ));
    let text = sql(q);
    assert!(
        text.contains("COUNT(*) FILTER (WHERE EXISTS (SELECT 1 FROM \"stop\""),
        "{text}"
    );
    assert!(
        text.contains("LEFT JOIN \"station\" AS \"diverted\""),
        "{text}"
    );
}

/// An aggregate is used as a `Typed` is: its type, computed on, cast.
#[test]
fn an_aggregate_is_an_expression() {
    let most: Typed<i32, Null> = func::max(Wagon::capacity()).expr();
    let _ = most;
    let share = func::sum(Wagon::capacity())
        .filter(Wagon::kind().eq("seats"))
        .cast::<f64>()
        / func::sum(Wagon::capacity()).cast::<f64>();
    let text = sql(Query::<Wagon>::new().select(share));
    assert!(
        text.starts_with("SELECT (CAST(CAST(SUM(\"t0\".\"capacity\") FILTER (WHERE"),
        "{text}"
    );
}

/// An aggregate is a sub-query's scalar value, as a `Typed` is.
#[test]
fn an_aggregate_is_a_scalar() {
    let largest: Typed<i32, Null> = Query::<Wagon>::new().scalar(func::max(Wagon::capacity()));
    let same: Typed<i32, Null> = Query::<Wagon>::new().scalar(func::max(Wagon::capacity()).expr());
    let _ = (largest, same, Stop::rank());
}

/// Texts joined, and gathered in an array: both sorted by the value; a
/// filter applies to the joined one.
#[test]
fn texts_aggregated() {
    let joined: Typed<String, Null> = func::string_agg(Wagon::kind(), ", ")
        .filter(Wagon::capacity().ge(10))
        .expr();
    let q = Query::<Wagon>::new().select((joined, Wagon::kind().upper().array_agg()));
    assert_eq!(
        sql(q),
        "SELECT string_agg(\"t0\".\"kind\", $1 ORDER BY \"t0\".\"kind\") FILTER (WHERE \
         \"t0\".\"capacity\" >= CAST($2 AS bigint)), ARRAY_AGG(upper(\"t0\".\"kind\") ORDER BY \
         upper(\"t0\".\"kind\"))\nFROM \"wagon\" AS \"t0\"\n-- [Text(\", \"), Int(10)]"
    );
}
