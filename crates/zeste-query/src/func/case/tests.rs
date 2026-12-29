//! The SQL of `case`.

use crate::func;
use crate::path::{Null, Typed};
use crate::query::{Query, Update};
use crate::testing::{Journey, Station, Stop, Wagon, sql};

fn selected<M: crate::Unscoped, T, N: crate::path::Nullity>(value: Typed<T, N>) -> String {
    sql(Query::<M>::new().select(value))
}

/// The plan's example: paths and a value, the value cast.
#[test]
fn branches_of_paths_and_a_value() {
    let seats: Typed<i32> = func::case()
        .when(Wagon::kind().eq("seats"), Wagon::capacity())
        .when(Wagon::kind().eq("sleeper"), Wagon::capacity() / 2)
        .default(0);
    assert_eq!(
        selected::<Wagon, _, _>(seats),
        "SELECT CASE WHEN \"t0\".\"kind\" = $1 THEN \"t0\".\"capacity\" \
         WHEN \"t0\".\"kind\" = $2 THEN (\"t0\".\"capacity\" / $3) ELSE CAST($4 AS integer) END\n\
         FROM \"wagon\" AS \"t0\"\n\
         -- [Text(\"seats\"), Text(\"sleeper\"), Int(2), Int(0)]"
    );
}

/// Values only: the type is said; each value is cast.
#[test]
fn values_only() {
    let state: Typed<String> = func::case::<String>()
        .when(Station::opened().is_null(), "planned")
        .default("open");
    assert_eq!(
        selected::<Station, _, _>(state),
        "SELECT CASE WHEN \"t0\".\"opened\" IS NULL THEN CAST($1 AS text) ELSE CAST($2 AS text) END\n\
         FROM \"station\" AS \"t0\"\n-- [Text(\"planned\"), Text(\"open\")]"
    );
}

/// Without a default, the case may be null; a nullable branch too.
#[test]
fn without_a_default_it_may_be_null() {
    let first: Typed<_, Null> = func::case()
        .when(Stop::rank().eq(1), Stop::arrives_at())
        .end();
    assert_eq!(
        selected::<Stop, _, _>(first),
        "SELECT CASE WHEN \"t0\".\"rank\" = CAST($1 AS bigint) THEN \"t0\".\"arrives_at\" END\n\
         FROM \"stop\" AS \"t0\"\n-- [Int(1)]"
    );
    let _: Typed<i32, Null> = func::case()
        .when(Stop::rank().eq(1), None::<i32>)
        .default(Stop::rank());
    let _: Typed<i32, Null> = func::case::<i32>().end();
}

/// A condition through a relation to many is an `EXISTS`; through a
/// key, a `LEFT JOIN` that stays one; a case in a case.
#[test]
fn conditions_and_nesting() {
    let late = func::case::<i32>()
        .when(Journey::stops().any(Stop::rank().gt(3)), 2)
        .when(Journey::diverted().col::<String>("city").eq("Paris"), 1)
        .default(
            func::case::<i32>()
                .when(Journey::code().like("T%"), 3)
                .default(0),
        );
    let q = Query::<Journey>::new().select(late);
    let text = sql(q);
    assert!(
        text.contains("CASE WHEN EXISTS (SELECT 1 FROM \"stop\""),
        "{text}"
    );
    assert!(
        text.contains("LEFT JOIN \"station\" AS \"diverted\""),
        "{text}"
    );
    assert!(
        text.contains("ELSE CASE WHEN \"t0\".\"code\" LIKE $"),
        "{text}"
    );
}

/// A case is ordered by, grouped by (by position), summed, written.
#[test]
fn a_case_is_an_expression_like_another() {
    let kind = || {
        func::case::<String>()
            .when(Wagon::capacity().ge(100), "freight")
            .default("passengers")
    };
    let q = Query::<Wagon>::new()
        .group_by(kind())
        .select((kind(), func::sum(kind().length())))
        .order_by([kind().desc()]);
    let text = sql(q);
    assert!(text.ends_with("GROUP BY 1\nORDER BY 1 DESC\n-- [Int(100), Text(\"freight\"), Text(\"passengers\"), Int(100), Text(\"freight\"), Text(\"passengers\")]"), "{text}");
    let update = Update::<Wagon>::new()
        .filter(Wagon::kind().eq("seats"))
        .set(
            Wagon::capacity(),
            func::case()
                .when(Wagon::capacity().lt(10), 10)
                .default(Wagon::capacity()),
        );
    let text = update.to_sql().expect("renders").to_string();
    assert!(text.contains("SET \"capacity\" = CASE WHEN"), "{text}");
}
