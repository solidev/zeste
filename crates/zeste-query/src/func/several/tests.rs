//! The SQL of the functions of several values.

use crate::func;
use crate::path::{Null, Typed};
use crate::query::Query;
use crate::testing::{Journey, Station, Stop, Wagon, sql};

fn on<M: crate::Unscoped, T, N: crate::path::Nullity>(value: Typed<T, N>) -> String {
    let text = sql(Query::<M>::new().select(value));
    let (columns, rest) = text.split_once("\nFROM").expect("a FROM");
    let params = rest.split_once("\n-- ").map(|(_, p)| p).unwrap_or("");
    format!("{} {params}", columns.trim_start_matches("SELECT "))
        .trim_end()
        .to_owned()
}

#[test]
fn coalesce_greatest_least_take_a_tuple() {
    let at: Typed<_> = func::coalesce((Stop::arrives_at(), func::now()));
    assert_eq!(
        on::<Stop, _, _>(at),
        "COALESCE(\"t0\".\"arrives_at\", NOW())"
    );
    let both_null: Typed<_, Null> = func::coalesce((Stop::arrives_at(), Stop::arrives_at()));
    let _ = both_null;
    assert_eq!(
        on::<Wagon, _, _>(func::greatest((
            Wagon::capacity(),
            20,
            Wagon::capacity() * 2
        ))),
        "GREATEST(\"t0\".\"capacity\", $1, (\"t0\".\"capacity\" * $2)) [Int(20), Int(2)]"
    );
    assert_eq!(
        on::<Journey, _, _>(func::least((Journey::arrives_at(), Journey::departs_at()))),
        "LEAST(\"t0\".\"arrives_at\", \"t0\".\"departs_at\")"
    );
}

#[test]
fn null_if_may_be_null() {
    let city: Typed<String, Null> = func::null_if(Station::city(), "");
    assert_eq!(
        on::<Station, _, _>(city),
        "NULLIF(\"t0\".\"city\", $1) [Text(\"\")]"
    );
}

/// Django's form: a nullable text in `COALESCE(x, '')`, a value cast to
/// a text, never null.
#[test]
fn concat_is_never_null() {
    let label: Typed<String> = func::concat((
        Station::name(),
        " – ",
        func::null_if(Station::city(), ""),
        Station::platforms().cast::<String>(),
    ));
    assert_eq!(
        on::<Station, _, _>(label),
        "(((\"t0\".\"name\" || CAST($1 AS text)) || COALESCE(NULLIF(\"t0\".\"city\", $2), '')) || CAST(\"t0\".\"platforms\" AS text)) [Text(\" – \"), Text(\"\")]"
    );
}

#[test]
fn call_with_takes_a_tuple() {
    let trimmed: Typed<String> = func::call_with("ltrim", (Station::name(), "0"));
    assert_eq!(
        on::<Station, _, _>(trimmed),
        "ltrim(\"t0\".\"name\", $1) [Text(\"0\")]"
    );
}
