//! Making migrations: what is compared, what is asked, what is written.
//! No database is needed for any of it.
//!
//! The helpers and the comparison of columns are here; in `migrations/`:
//! renames, the files written, indexes and names.
#![cfg(feature = "postgres")]

use std::path::PathBuf;

use zeste_db::migrations::{
    Ask, Domain, INDEX, NoRename, Operation, Renames, State, TO_COMPLETE, clashes, diff, make,
    migrations_of, ordered, pending_changes, recorded_state, stale_indexes, unmigrated, written,
};
use zeste_query::{CheckDef, ColumnDef, IndexDef, OnDelete, Reference, Table, UniqueDef};

/// A column of a model, as the `Model` derive would describe it.
fn column(name: &'static str, sql_type: &'static str) -> ColumnDef {
    ColumnDef {
        primary_key: name == "id",
        ..ColumnDef::new(name, sql_type)
    }
}

fn key(name: &'static str, table: &'static str, on_delete: OnDelete) -> ColumnDef {
    ColumnDef {
        references: Some(Reference::new(table, "id", on_delete)),
        ..column(name, "bigint")
    }
}

fn nullable(column: ColumnDef) -> ColumnDef {
    ColumnDef {
        nullable: true,
        ..column
    }
}

fn table(name: &'static str, columns: Vec<ColumnDef>) -> Table {
    Table::new(name, Box::leak(columns.into_boxed_slice()))
}

/// An empty folder for the migrations of a test.
fn folder(test: &str, domain: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("migrations")
        .join(test)
        .join(domain);
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn summaries(ops: &[Operation]) -> Vec<String> {
    ops.iter().map(Operation::summary).collect()
}

fn shelf() -> Table {
    table(
        "shelf",
        vec![
            column("id", "bigint"),
            column("title", "character varying(50)"),
            nullable(key("room_id", "room", OnDelete::SetNull)),
        ],
    )
}

fn room() -> Table {
    table("room", vec![column("id", "bigint"), column("name", "text")])
}

#[test]
fn the_first_migration_creates_tables_then_their_keys() {
    let ops = diff(
        &State::default(),
        &State::of(&[shelf(), room()]),
        &mut NoRename,
    );
    // The key comes after both tables, whatever the order of the models.
    assert_eq!(
        summaries(&ops),
        ["create shelf", "create room", "key shelf.room_id"]
    );
    let sql: Vec<String> = ops.iter().map(Operation::sql).collect();
    assert!(sql[0].contains(r#""room_id" bigint"#) && !sql[0].contains("REFERENCES"));
    assert_eq!(
        sql[2],
        "ALTER TABLE \"shelf\" ADD CONSTRAINT \"shelf_room_id_fkey\" FOREIGN KEY (\"room_id\") \
         REFERENCES \"room\" (\"id\") ON DELETE SET NULL;\n\
         CREATE INDEX \"shelf_room_id_idx\" ON \"shelf\" (\"room_id\");"
    );
}

#[test]
fn every_kind_of_change_of_a_column() {
    let before = State::of(&[table(
        "book",
        vec![
            column("id", "bigint"),
            column("title", "character varying(50)"),
            nullable(column("pages", "integer")),
            column("status", "text"),
        ],
    )]);
    let after = State::of(&[table(
        "book",
        vec![
            column("id", "bigint"),
            column("title", "character varying(200)"),
            column("pages", "integer"),
            ColumnDef {
                default: Some("'OK'"),
                unique: true,
                ..column("status", "text")
            },
            nullable(column("note", "text")),
        ],
    )]);
    let ops = diff(&before, &after, &mut NoRename);
    let sql: Vec<String> = ops.iter().map(Operation::sql).collect();
    assert_eq!(
        sql,
        [
            r#"ALTER TABLE "book" ADD COLUMN "note" text;"#,
            r#"ALTER TABLE "book" ALTER COLUMN "title" TYPE character varying(200) USING "title"::character varying(200);"#,
            r#"ALTER TABLE "book" ALTER COLUMN "pages" SET NOT NULL;"#,
            r#"ALTER TABLE "book" ALTER COLUMN "status" SET DEFAULT 'OK';"#,
            r#"ALTER TABLE "book" ADD CONSTRAINT "book_status_key" UNIQUE ("status");"#,
        ]
    );
    // And nothing when nothing changed.
    assert!(diff(&after, &after, &mut NoRename).is_empty());
}

/// A `time` and an `interval` are types as any other: added, retyped
/// from a text, their SQL type a string the migration writes.
#[test]
fn a_time_and_an_interval_added_and_retyped() {
    let stop = |opens: &'static str, extra: bool| {
        let mut columns = vec![
            column("id", "bigint"),
            nullable(column("opens", opens)),
            nullable(column("wait", if extra { "interval" } else { "text" })),
        ];
        if extra {
            columns.push(nullable(column("dwell", "interval")));
        }
        State::of(&[table("stop", columns)])
    };
    let ops = diff(
        &stop("text", false),
        &stop("time without time zone", true),
        &mut NoRename,
    );
    assert_eq!(
        statements(&ops),
        [
            r#"ALTER TABLE "stop" ADD COLUMN "dwell" interval;"#,
            r#"ALTER TABLE "stop" ALTER COLUMN "opens" TYPE time without time zone USING "opens"::time without time zone;"#,
            r#"ALTER TABLE "stop" ALTER COLUMN "wait" TYPE interval USING "wait"::interval;"#,
        ]
    );
}

fn statements(ops: &[Operation]) -> Vec<String> {
    ops.iter().map(Operation::sql).collect()
}

#[test]
fn a_spatial_retype_converts_its_rows_or_says_it_cannot() {
    let shapes = |shape: &'static str| {
        State::of(&[table(
            "commune",
            vec![column("id", "bigint"), nullable(column("shape", shape))],
        )])
    };
    let ops = diff(
        &shapes("geography(Polygon,4326)"),
        &shapes("geography(MultiPolygon,4326)"),
        &mut NoRename,
    );
    assert_eq!(
        statements(&ops),
        [
            r#"ALTER TABLE "commune" ALTER COLUMN "shape" TYPE geography(MultiPolygon,4326) USING ST_Multi("shape"::geometry)::geography(MultiPolygon,4326);"#
        ]
    );
    // Back again, nothing converts for sure: the migration is to complete.
    let ops = diff(
        &shapes("geography(MultiPolygon,4326)"),
        &shapes("geography(Polygon,4326)"),
        &mut NoRename,
    );
    let sql = statements(&ops).join("\n");
    assert!(sql.starts_with(TO_COMPLETE), "{sql}");
    assert!(
        sql.ends_with(r#"USING "shape"::geography(Polygon,4326);"#),
        "{sql}"
    );
}

#[path = "migrations/renames.rs"]
mod renames;

#[path = "migrations/files.rs"]
mod files;

#[path = "migrations/indexes.rs"]
mod indexes;

#[path = "migrations/views.rs"]
mod views;
