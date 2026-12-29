//! The SQL of lists, maps and any JSON held in a JSON column.

use super::specs::specs;
use crate::path::{Null, Typed};
use crate::query::Query;
use crate::testing::{Wagon, sql};

/// The `WHERE` of a query of wagons filtered by `cond`, and its values.
fn filter(cond: crate::Cond) -> String {
    let sql = sql(Query::<Wagon>::new().filter(cond));
    sql.split_once("WHERE ")
        .map(|(_, w)| w.to_owned())
        .unwrap_or(sql)
}

#[test]
fn a_list_contains_and_overlaps_at_the_column_s_root() {
    assert_eq!(
        filter(specs().storages().contains([12, 14])),
        "\"t0\".\"specs\" @> $1\n-- [Json(Object {\"storages\": Array [Number(12), Number(14)]})]"
    );
    assert_eq!(
        filter(specs().storages().overlaps([1, 2])),
        "\"t0\".\"specs\" @> $1 OR \"t0\".\"specs\" @> $2\n\
         -- [Json(Object {\"storages\": Array [Number(1)]}), Json(Object {\"storages\": Array [Number(2)]})]"
    );
    assert_eq!(filter(specs().storages().overlaps([])), "FALSE");
}

#[test]
fn a_list_s_length_emptiness_and_element() {
    assert_eq!(
        filter(specs().storages().len().gt(2)),
        "CAST(jsonb_array_length(COALESCE((\"t0\".\"specs\" -> 'storages'), '[]'::jsonb)) AS bigint) > CAST($1 AS bigint)\n-- [Int(2)]"
    );
    assert_eq!(
        filter(specs().storages().is_empty()),
        "COALESCE((\"t0\".\"specs\" -> 'storages'), '[]'::jsonb) = '[]'::jsonb"
    );
    let first: Typed<i64, Null> = specs().storages().at(0);
    assert_eq!(
        filter(first.eq(3)),
        "CAST((\"t0\".\"specs\" -> 'storages' ->> CAST($1 AS integer)) AS bigint) = CAST($2 AS bigint)\n-- [Int(0), Int(3)]"
    );
}

#[test]
fn a_map_s_key_is_a_parameter() {
    let one: Typed<i64, Null> = specs().by_kind().get("1G");
    assert_eq!(
        filter(one.gt(5)),
        "CAST((\"t0\".\"specs\" -> 'by_kind' ->> CAST($1 AS text)) AS bigint) > CAST($2 AS bigint)\n-- [Text(\"1G\"), Int(5)]"
    );
    assert_eq!(
        filter(specs().by_kind().has_key("1G")),
        "(\"t0\".\"specs\" -> 'by_kind') ? $1\n-- [Text(\"1G\")]"
    );
    assert_eq!(
        filter(
            specs()
                .by_kind()
                .has_all_keys(["a".to_owned(), "b".to_owned()])
        ),
        "(\"t0\".\"specs\" -> 'by_kind') ?& $1\n-- [TextArray([\"a\", \"b\"])]"
    );
    assert_eq!(
        filter(specs().by_kind().is_empty()),
        "(\"t0\".\"specs\" -> 'by_kind') = '{}'::jsonb"
    );
}

#[test]
fn any_json_is_asked_by_name() {
    assert_eq!(
        filter(specs().extra().path(["a", "b"]).text().eq("x")),
        "(\"t0\".\"specs\" -> 'extra' -> CAST($1 AS text) ->> CAST($2 AS text)) = $3\n-- [Text(\"a\"), Text(\"b\"), Text(\"x\")]"
    );
    assert_eq!(
        filter(specs().extra().contains(serde_json::json!({"k": 1}))),
        "\"t0\".\"specs\" @> $1\n-- [Json(Object {\"extra\": Object {\"k\": Number(1)}})]"
    );
}
