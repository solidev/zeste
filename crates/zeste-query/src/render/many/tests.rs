//! The SQL of many rows: `unnest` with each column's cast, `WITH
//! ORDINALITY`, an array column's texts, the conflicts, the update.

use super::{render_insert_many, render_update_many};
use crate::query::{ArrayColumn, OnConflict, Set, Target};
use crate::value::Value;

fn column(name: &'static str, sql_type: &'static str, values: Vec<Value>) -> ArrayColumn {
    ArrayColumn {
        name,
        sql_type,
        values,
    }
}

fn communes() -> Vec<ArrayColumn> {
    vec![
        column(
            "insee",
            "character varying(20)",
            vec![Value::Text("29019".into()), Value::Text("29232".into())],
        ),
        column(
            "position",
            "geometry(Point,4326)",
            vec![Value::Null, Value::Null],
        ),
        column(
            "flags",
            "character varying(40)[]",
            vec![Value::TextArray(vec!["a\"b".into()]), Value::Null],
        ),
    ]
}

#[test]
fn an_insert_of_arrays_in_order() {
    let pg = crate::DefaultDialect::default();
    let sql = render_insert_many("commune", &communes(), None, &["id", "insee"], &pg).unwrap();
    assert_eq!(
        sql.text,
        "INSERT INTO \"commune\" (\"insee\", \"position\", \"flags\")\n\
         SELECT u.\"insee\", u.\"position\", u.\"flags\"::character varying[]\n\
         FROM unnest($1::character varying[], $2::geometry[], $3::text[]) WITH ORDINALITY \
         AS u(\"insee\", \"position\", \"flags\", \"zeste_rank\")\n\
         ORDER BY u.\"zeste_rank\"\nRETURNING \"id\", \"insee\""
    );
    assert_eq!(
        sql.params[2],
        Value::Array(vec![Value::Text(r#"{"a\"b"}"#.into()), Value::Null])
    );
}

#[test]
fn conflicts_of_many_rows() {
    let pg = crate::DefaultDialect::default();
    let ignore = OnConflict::Nothing(None);
    let sql = render_insert_many("commune", &communes(), Some(&ignore), &["id"], &pg).unwrap();
    assert!(
        sql.text
            .contains("ORDER BY u.\"zeste_rank\"\nON CONFLICT DO NOTHING\nRETURNING")
    );
    let target = Target {
        columns: vec!["insee"],
        condition: Some("insee <> ''"),
    };
    let update = OnConflict::Update(target, vec![Set::Excluded("flags")]);
    let sql = render_insert_many("commune", &communes(), Some(&update), &["id"], &pg).unwrap();
    assert!(sql.text.contains(
        "ON CONFLICT (\"insee\") WHERE insee <> '' DO UPDATE\nSET \"flags\" = EXCLUDED.\"flags\"\n"
    ));
}

#[test]
fn an_update_by_keys() {
    let pg = crate::DefaultDialect::default();
    let key = column("id", "bigint", vec![Value::Int(1), Value::Int(2)]);
    let sql = render_update_many("commune", &key, &communes()[1..], &pg).unwrap();
    assert_eq!(
        sql.text,
        "UPDATE \"commune\" AS t0\nSET \"position\" = u.\"position\", \
         \"flags\" = u.\"flags\"::character varying[]\n\
         FROM unnest($1::bigint[], $2::geometry[], $3::text[]) AS u(\"id\", \"position\", \"flags\")\n\
         WHERE t0.\"id\" = u.\"id\""
    );
    assert!(render_update_many("commune", &key, &[], &pg).is_err());
}

#[test]
fn types_lose_their_modifiers() {
    assert_eq!(
        super::arrays::unmodified("geometry(Point,4326)"),
        "geometry"
    );
    assert_eq!(
        super::arrays::unmodified("timestamp(3) with time zone"),
        "timestamp with time zone"
    );
    assert_eq!(super::arrays::unmodified("numeric(10, 2)[]"), "numeric[]");
}
