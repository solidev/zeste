//! The SQL of the functions of numbers.

use crate::path::Typed;
use crate::query::Query;
use crate::testing::{Station, sql};

fn selected<T, N: crate::path::Nullity>(value: Typed<T, N>) -> String {
    sql(Query::<Station>::new().select(value)).replace("\nFROM \"station\" AS \"t0\"", "")
}

#[test]
fn functions_of_a_number_keep_its_type() {
    let p = || Station::platforms();
    let abs: Typed<i32> = p().abs();
    assert_eq!(selected(abs), "SELECT ABS(\"t0\".\"platforms\")");
    let round: Typed<i32> = p().round();
    assert_eq!(
        selected(round),
        "SELECT CAST(ROUND(\"t0\".\"platforms\") AS integer)"
    );
    let ratio = || p().cast::<f64>() / 3.0;
    assert_eq!(
        selected(ratio().ceil()),
        "SELECT CAST(CEIL((CAST(\"t0\".\"platforms\" AS double precision) / $1)) AS double precision)\n-- [Float(3.0)]"
    );
    assert_eq!(
        selected(ratio().floor()),
        "SELECT CAST(FLOOR((CAST(\"t0\".\"platforms\" AS double precision) / $1)) AS double precision)\n-- [Float(3.0)]"
    );
}

#[cfg(feature = "decimal")]
#[test]
fn a_decimal_rounds_to_digits() {
    let price = p_decimal();
    assert_eq!(
        selected(price.round_to(2)),
        "SELECT ROUND(CAST(\"t0\".\"platforms\" AS numeric), $1)\n-- [Int(2)]"
    );
}

#[cfg(feature = "decimal")]
fn p_decimal() -> Typed<rust_decimal::Decimal> {
    Station::platforms().cast::<rust_decimal::Decimal>()
}
