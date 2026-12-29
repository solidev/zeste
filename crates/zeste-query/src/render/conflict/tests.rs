//! The SQL of an insert's `ON CONFLICT`: by a unique, a partial one,
//! `DO NOTHING`, `DO UPDATE` of a behaviour's column, `xmax`.

use crate::query::{Insert, OnConflict, Target, Update};
use crate::testing::Station;

fn station() -> Insert<Station> {
    Insert::new()
        .value(Station::name(), "Brest")
        .value(Station::city(), "Brest")
}

fn target(columns: &[&'static str], condition: Option<&'static str>) -> Target {
    Target {
        columns: columns.to_vec(),
        condition,
    }
}

#[test]
fn do_nothing_with_or_without_a_target() {
    let any = station().on_conflict(OnConflict::Nothing(None));
    assert_eq!(
        any.to_sql().unwrap().text,
        "INSERT INTO \"station\" (\"name\", \"city\")\nVALUES ($1, $2)\nON CONFLICT DO NOTHING\n\
         RETURNING \"id\", \"name\", \"city\", \"opened\", \"platforms\""
    );
    let named = station().on_conflict(OnConflict::Nothing(Some(target(
        &["name"],
        Some("city <> ''"),
    ))));
    assert!(
        named
            .to_sql()
            .unwrap()
            .text
            .contains("\nON CONFLICT (\"name\") WHERE city <> '' DO NOTHING\n"),
    );
}

#[test]
fn do_update_sets_the_update_s_columns_and_says_what_was_created() {
    let update = Update::<Station>::new()
        .set(Station::city(), "Brest")
        .set(Station::platforms(), 6);
    let upsert = station().on_conflict(OnConflict::update(target(&["name"], None), update));
    let sql = upsert
        .render_upsert(&crate::DefaultDialect::default())
        .unwrap();
    assert_eq!(
        sql.text,
        "INSERT INTO \"station\" (\"name\", \"city\")\nVALUES ($1, $2)\n\
         ON CONFLICT (\"name\") DO UPDATE\nSET \"city\" = $3, \"platforms\" = $4\n\
         RETURNING (xmax = 0), \"id\", \"name\", \"city\", \"opened\", \"platforms\""
    );
    assert_eq!(sql.params.len(), 4);
}

#[test]
fn do_update_of_excluded_values() {
    let sets = vec![
        crate::query::Set::Excluded("city"),
        crate::query::Set::Excluded("platforms"),
    ];
    let upsert = station().on_conflict(OnConflict::Update(target(&["name"], None), sets));
    assert!(upsert.to_sql().unwrap().text.contains(
        "ON CONFLICT (\"name\") DO UPDATE\nSET \"city\" = EXCLUDED.\"city\", \"platforms\" = EXCLUDED.\"platforms\"\n"
    ));
}
