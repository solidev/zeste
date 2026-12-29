//! `GROUP BY` and `ORDER BY` by position.

use crate::func;
use crate::query::Query;
use crate::testing::{Station, sql};

/// A key that is selected is written by its position: its parameter is
/// sent once, and the ordering by it too.
#[test]
fn a_selected_key_is_written_by_its_position() {
    let tens = || Station::platforms() / 10;
    let q = Query::<Station>::new()
        .group_by(tens())
        .select((tens(), func::count()))
        .order_by([tens().desc(), func::count().asc()]);
    assert_eq!(
        sql(q),
        "SELECT (\"t0\".\"platforms\" / $1), COUNT(*)\n\
         FROM \"station\" AS \"t0\"\n\
         GROUP BY 1\n\
         ORDER BY 1 DESC, 2\n-- [Int(10)]"
    );
}

/// A key that is not selected is written out; a query without groups
/// orders by its expressions.
#[test]
fn other_keys_are_written_out() {
    let q = Query::<Station>::new()
        .group_by(Station::city())
        .select(func::count());
    assert_eq!(
        sql(q),
        "SELECT COUNT(*)\nFROM \"station\" AS \"t0\"\nGROUP BY \"t0\".\"city\""
    );
    let q = Query::<Station>::new()
        .select(Station::city())
        .order_by([Station::city().asc()]);
    assert_eq!(
        sql(q),
        "SELECT \"t0\".\"city\"\nFROM \"station\" AS \"t0\"\nORDER BY \"t0\".\"city\""
    );
}
