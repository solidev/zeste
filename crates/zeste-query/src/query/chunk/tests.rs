//! The SQL of a query's chunks: the first, the next, a `select`.

use crate::query::Query;
use crate::testing::Station;
use crate::value::Value;

/// A chunk's SQL and parameters.
fn chunk<M: crate::meta::Model, Out>(query: &Query<M, Out>, after: Option<i64>) -> String {
    let select = query.chunk(after.map(Value::Int), 3).unwrap();
    let rendered = select.render(&crate::dialect::Postgres).unwrap();
    format!("{}\n-- {:?}", rendered.text, rendered.params)
}

#[test]
fn the_first_chunk_and_the_next() {
    let query = Query::<Station>::new()
        .filter(Station::city().eq("Paris"))
        .order_by([Station::name().asc()]);
    let first = chunk(&query, None);
    assert!(
        first.ends_with(
            "WHERE \"t0\".\"city\" = $1\nORDER BY \"t0\".\"id\"\nLIMIT 3\n-- [Text(\"Paris\")]"
        ),
        "{first}"
    );
    assert!(
        first.contains(", \"t0\".\"id\" AS \"__zeste_chunk_key\"\nFROM"),
        "{first}"
    );
    let next = chunk(&query, Some(12));
    assert!(
        next.contains(
            "WHERE \"t0\".\"city\" = $1 AND \"t0\".\"id\" > CAST($2 AS bigint)\nORDER BY"
        ),
        "{next}"
    );
}

#[test]
fn a_select_gets_the_key_last() {
    let query = Query::<Station>::new().select((Station::name(),));
    let first = chunk(&query, None);
    assert!(
        first.starts_with("SELECT \"t0\".\"name\", \"t0\".\"id\" AS \"__zeste_chunk_key\"\n"),
        "{first}"
    );
}

#[test]
fn an_offset_or_a_grouping_is_refused() {
    let offset = Query::<Station>::new().offset(10).chunk(None, 3);
    assert!(
        offset
            .unwrap_err()
            .to_string()
            .contains("an offset skips rows")
    );
    let grouped = Query::<Station>::new()
        .group_by(Station::city())
        .chunk(None, 3);
    assert!(grouped.unwrap_err().to_string().contains("a grouped query"));
}
