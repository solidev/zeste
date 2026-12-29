//! The SQL of the functions of texts.

use crate::path::{Null, Typed};
use crate::query::Query;
use crate::testing::{Station, sql};

/// What a query of stations selecting `value` writes before `FROM`, and
/// its parameters.
fn selected<T, N: crate::path::Nullity>(value: Typed<T, N>) -> String {
    sql(Query::<Station>::new().select(value)).replace("\nFROM \"station\" AS \"t0\"", "")
}

#[test]
fn functions_of_a_text() {
    let name = || Station::name();
    assert_eq!(selected(name().lower()), "SELECT lower(\"t0\".\"name\")");
    let length: Typed<i32> = name().length();
    assert_eq!(selected(length), "SELECT length(\"t0\".\"name\")");
    assert_eq!(selected(name().trim()), "SELECT btrim(\"t0\".\"name\")");
    assert_eq!(
        selected(name().substr(2, 3)),
        "SELECT substr(\"t0\".\"name\", $1, $2)\n-- [Int(2), Int(3)]"
    );
    assert_eq!(
        selected(name().replace("Gare", "Station")),
        "SELECT replace(\"t0\".\"name\", $1, $2)\n-- [Text(\"Gare\"), Text(\"Station\")]"
    );
    assert_eq!(
        selected(name().left(3).upper()),
        "SELECT upper(left(\"t0\".\"name\", $1))\n-- [Int(3)]"
    );
    assert_eq!(
        selected(name().right(Station::platforms())),
        "SELECT right(\"t0\".\"name\", \"t0\".\"platforms\")"
    );
}

/// An argument that may be null makes the result one.
#[test]
fn the_arguments_nullity_is_kept() {
    let _: Typed<String, Null> = Station::name().left(None::<i32>);
    let _: Typed<String> = Station::city().substr(1, Station::platforms());
}

/// What a query of stations filtered by `cond` writes after `WHERE`.
fn kept(cond: crate::expr::Cond) -> String {
    let text = sql(Query::<Station>::new().filter(cond));
    text[text.find("WHERE ").expect("a WHERE") + 6..].to_owned()
}

/// Django's lookups on a text: `LIKE` with the term escaped, in capitals
/// when the case does not matter.
#[test]
fn the_lookups_of_a_text() {
    let name = || Station::name();
    let like = |p: &str| format!("\"t0\".\"name\" LIKE $1\n-- [Text({p:?})]");
    assert_eq!(kept(name().contains("50%_off")), like(r"%50\%\_off%"));
    assert_eq!(kept(name().startswith("Gare")), like("Gare%"));
    assert_eq!(kept(name().endswith("Nord")), like("%Nord"));
    assert_eq!(
        kept(name().iendswith("nord")),
        "upper(\"t0\".\"name\") LIKE upper($1)\n-- [Text(\"%nord\")]"
    );
}
