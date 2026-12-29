//! Materialized views (`Domain::materialized_view`): made after the
//! tables, made again when their query changes or when anything else of
//! the domain changes (a column a view reads cannot change under it),
//! dropped first when gone.

use super::*;
use zeste_db::migrations::ObjectState;

fn view(select: &str) -> ObjectState {
    ObjectState {
        kind: "MATERIALIZED VIEW".to_owned(),
        name: "shelf_counts".to_owned(),
        sql: format!("CREATE MATERIALIZED VIEW \"shelf_counts\" AS {select} WITH DATA;"),
    }
}

fn state(tables: &[Table], views: Vec<ObjectState>) -> State {
    State {
        objects: views,
        ..State::of(tables)
    }
}

#[test]
fn a_view_after_its_tables_made_again_when_they_change() {
    let empty = State::default();
    let first = state(&[shelf()], vec![view("SELECT 1 AS n")]);
    let ops = diff(&empty, &first, &mut NoRename);
    let made = summaries(&ops);
    assert_eq!(
        made.last().map(String::as_str),
        Some("create materialized view shelf_counts"),
        "{made:?}"
    );
    assert!(made[0].starts_with("create shelf"), "{made:?}");
    // Nothing changed: nothing to do.
    assert!(diff(&first, &first, &mut NoRename).is_empty());
    // Its query changed: dropped, made again.
    let changed = state(&[shelf()], vec![view("SELECT 2 AS n")]);
    assert_eq!(
        summaries(&diff(&first, &changed, &mut NoRename)),
        [
            "drop materialized view shelf_counts",
            "create materialized view shelf_counts"
        ]
    );
    // A table changed: the view dropped first, made again last.
    let wider = table(
        "shelf",
        vec![
            column("id", "bigint"),
            column("title", "text"),
            nullable(column("note", "text")),
        ],
    );
    let later = state(&[wider], vec![view("SELECT 1 AS n")]);
    let ops = summaries(&diff(&first, &later, &mut NoRename));
    assert_eq!(
        ops.first().map(String::as_str),
        Some("drop materialized view shelf_counts"),
        "{ops:?}"
    );
    assert_eq!(
        ops.last().map(String::as_str),
        Some("create materialized view shelf_counts"),
        "{ops:?}"
    );
    // Gone: dropped first.
    let gone = state(&[shelf()], vec![]);
    assert_eq!(
        summaries(&diff(&first, &gone, &mut NoRename)),
        ["drop materialized view shelf_counts"]
    );
}
