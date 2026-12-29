//! The SQL of a JSON column's nodes: scalars and their casts, deep keys,
//! defaults, nullity, containment at the root, writes of the column.

use super::specs::{Comfort, Specs, specs};
use crate::json::Json;
use crate::path::{Null, Typed};
use crate::query::{Query, Update};
use crate::testing::{Wagon, sql};

/// The `WHERE` of a query of wagons filtered by `cond`, and its values.
fn filter(cond: crate::Cond) -> String {
    let sql = sql(Query::<Wagon>::new().filter(cond));
    sql.split_once("WHERE ")
        .map(|(_, w)| w.to_owned())
        .unwrap_or(sql)
}

#[test]
fn a_scalar_is_its_text_cast_to_its_type_the_keys_written_in_the_sql() {
    assert_eq!(
        filter(specs().seats().gt(10)),
        "CAST((\"t0\".\"specs\" ->> 'seats') AS bigint) > CAST($1 AS bigint)\n-- [Int(10)]"
    );
    // A text is not cast.
    assert_eq!(
        filter(specs().name().eq("Corail")),
        "(\"t0\".\"specs\" ->> 'name') = $1\n-- [Text(\"Corail\")]"
    );
}

#[test]
fn a_deeper_key_chains_its_steps() {
    assert_eq!(
        filter(specs().comfort().level().ge(2)),
        "CAST((\"t0\".\"specs\" -> 'comfort' ->> 'level') AS smallint) >= CAST($1 AS bigint)\n-- [Int(2)]"
    );
}

#[test]
fn a_default_key_reads_what_rust_reads_and_one_by_a_function_may_be_missing() {
    let doors = specs().doors();
    assert_eq!(
        filter(doors.eq(2)),
        "COALESCE(CAST((\"t0\".\"specs\" ->> 'doors') AS integer), 0) = CAST($1 AS bigint)\n-- [Int(2)]"
    );
    let _floor: Typed<i64, Null> = specs().floor();
    let _note: Typed<f64, Null> = specs().note();
    assert_eq!(
        filter(specs().note().is_null()),
        "CAST((\"t0\".\"specs\" ->> 'note') AS double precision) IS NULL"
    );
}

#[test]
fn a_node_is_null_when_missing_or_json_null_and_contains_at_the_root() {
    assert_eq!(
        filter(specs().comfort().is_null()),
        "COALESCE((\"t0\".\"specs\" -> 'comfort'), 'null'::jsonb) = 'null'::jsonb"
    );
    assert_eq!(
        filter(
            specs()
                .comfort()
                .contains_json(serde_json::json!({"level": 1}))
        ),
        "\"t0\".\"specs\" @> $1\n-- [Json(Object {\"comfort\": Object {\"level\": Number(1)}})]"
    );
    assert_eq!(filter(specs().is_null()), "\"t0\".\"specs\" IS NULL");
}

#[test]
fn a_node_is_selected_as_its_json_and_the_column_is_written_whole() {
    let q = Query::<Wagon>::new().select((specs().comfort().value(), specs()));
    let _: Query<Wagon, (Json<Comfort>, Json<Specs>)> = q.clone();
    assert_eq!(
        sql(q),
        "SELECT (\"t0\".\"specs\" -> 'comfort'), \"t0\".\"specs\"\nFROM \"wagon\" AS \"t0\""
    );
    let update = Update::<Wagon>::new()
        .set(specs(), Json(Specs::default()))
        .filter(specs().seats().lt(1));
    let text = update.to_sql().unwrap().to_string();
    assert!(text.contains("SET \"specs\" = $1"), "{text}");
}
