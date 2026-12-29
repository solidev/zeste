//! The SQL of `.cast::<U>()` and of `func::value`.

use crate::func;
use crate::path::{Null, Typed};
use crate::query::Query;
use crate::testing::{Station, Wagon, sql};

#[test]
fn a_cast_names_the_sql_type() {
    let ratio: Typed<f64> = Wagon::capacity().cast::<f64>() / 3.0;
    let q = Query::<Wagon>::new().select(ratio);
    assert_eq!(
        sql(q),
        "SELECT (CAST(\"t0\".\"capacity\" AS double precision) / $1)\n\
         FROM \"wagon\" AS \"t0\"\n-- [Float(3.0)]"
    );
}

#[test]
fn a_cast_keeps_the_nullity() {
    let text: Typed<String, Null> = Station::opened().cast::<String>();
    let q = Query::<Station>::new().select(text);
    assert_eq!(
        sql(q),
        "SELECT CAST(\"t0\".\"opened\" AS text)\nFROM \"station\" AS \"t0\""
    );
}

#[test]
fn a_value_is_cast_to_its_type() {
    let q = Query::<Wagon>::new().select((
        func::value::<i32, _>(5),
        func::int(7),
        func::text("x"),
        func::value::<i32, _>(None::<i32>),
    ));
    assert_eq!(
        sql(q),
        "SELECT CAST($1 AS integer), CAST($2 AS bigint), CAST($3 AS text), CAST(NULL AS integer)\n\
         FROM \"wagon\" AS \"t0\"\n-- [Int(5), Int(7), Text(\"x\")]"
    );
}
