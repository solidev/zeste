//! The SQL of a query whose rows are found first.

use crate::func;
use crate::query::{Cte, Extra, Query};
use crate::testing::{Journey, Station, sql};

/// The filters, with the joins they need, find; the order, with its own,
/// sorts and cuts. Filters added after are among those that find.
#[test]
fn the_filters_find_and_the_order_sorts() {
    let q = Query::<Journey>::new()
        .filter(Journey::code().eq("J1"))
        .order_by([Journey::origin().col::<String>("city").asc()])
        .found_first()
        .filter(Journey::origin().col::<String>("city").eq("Rennes"))
        .limit(2)
        .offset(4);
    same(
        &sql(q),
        "WITH \"found\" AS MATERIALIZED (SELECT \"t0\".\"id\", \"t0\".\"code\", \"t0\".\"departs_at\", \
         \"t0\".\"arrives_at\", \"t0\".\"local\", \"t0\".\"origin_id\", \"t0\".\"diverted_id\" \
         FROM \"journey\" AS \"t0\" \
         INNER JOIN \"station\" AS \"origin\" ON \"origin\".\"id\" = \"t0\".\"origin_id\" \
         WHERE \"t0\".\"code\" = $1 AND \"origin\".\"city\" = $2)\n\
         SELECT \"t0\".\"id\", \"t0\".\"code\", \"t0\".\"departs_at\", \"t0\".\"arrives_at\", \
         \"t0\".\"local\", \"t0\".\"origin_id\", \"t0\".\"diverted_id\"\n\
         FROM \"found\" AS \"t0\"\n\
         INNER JOIN \"station\" AS \"origin\" ON \"origin\".\"id\" = \"t0\".\"origin_id\"\n\
         ORDER BY \"origin\".\"city\"\nLIMIT 2\nOFFSET 4\n\
         -- [Text(\"J1\"), Text(\"Rennes\")]",
    );
}

fn same(got: &str, expected: &str) {
    assert_eq!(got, expected, "\n{got}");
}

/// Columns selected and extra values are read from the rows found; the
/// CTEs of the query stay its own, whose names are not taken.
#[test]
fn columns_extras_and_ctes() {
    const TENS: Extra<i32> = Extra::new("tens");
    let cte = Cte::new(
        "found",
        &["city"],
        Query::<Station>::new().select(Station::city()),
    );
    let q = Query::<Station>::new()
        .with(&cte)
        .extra(TENS, Station::platforms() / 10)
        .filter(Station::city().in_sub(cte.select("city")))
        .order_by([TENS.value().desc()])
        .limit(1)
        .select((Station::name(), TENS.value()))
        .found_first();
    let text = sql(q);
    assert!(
        text.contains("\"found_\" AS MATERIALIZED (SELECT") && text.contains("FROM \"found_\""),
        "{text}"
    );
    assert!(
        text.contains("SELECT \"t0\".\"name\", \"t0\".\"tens\""),
        "{text}"
    );
    assert!(text.contains("ORDER BY \"t0\".\"tens\" DESC"), "{text}");
}

/// Without a page to cut, or in a shape it does not split, a query is left
/// as it is; so is its count.
#[test]
fn what_it_leaves_as_it_is() {
    let base = || Query::<Station>::new().filter(Station::city().eq("Rennes"));
    let order = || [Station::name().asc()];
    let plain = |q: Query<Station>| {
        let left = sql(q.clone());
        assert_eq!(left, sql(q.found_first()));
    };
    plain(base());
    plain(base().order_by(order()));
    plain(base().limit(2));
    plain(Query::<Station>::new().order_by(order()).limit(2));
    plain(base().order_by(order()).limit(2).for_update());
    let page = base().order_by(order()).limit(2);
    let count = |q: &Query<Station>| q.count().to_sql().unwrap();
    assert_eq!(count(&page), count(&page.clone().found_first()));
    let grouped = Query::<Station>::new()
        .filter(Station::city().eq("Rennes"))
        .group_by(Station::city())
        .select((Station::city(), func::count()))
        .order_by([func::count().desc()])
        .limit(2);
    assert_eq!(sql(grouped.clone()), sql(grouped.found_first()));
}

/// A union's rows are found the same way.
#[test]
fn a_union_too() {
    let city = |name: &str| Query::<Station>::new().filter(Station::city().eq(name));
    let q = city("Rennes")
        .union(city("Brest"))
        .filter(Station::platforms().gt(4))
        .order_by([Station::name().asc()])
        .limit(3)
        .found_first();
    let text = sql(q);
    assert!(text.contains("UNION"), "{text}");
    assert!(text.contains("FROM \"found\" AS \"t0\""), "{text}");
}
