//! Two states' enumerated types compared, and the SQL of each change.

use super::*;
use crate::postgres::migrations::diff::{NoRename, Renames, TO_COMPLETE, diff};
use crate::postgres::migrations::state::{ColumnState, TableState};

fn mood(labels: &[&str]) -> EnumState {
    EnumState {
        name: "mood".into(),
        labels: labels.iter().map(|l| (*l).to_owned()).collect(),
    }
}

fn column(name: &str, sql_type: &str, default: Option<&str>) -> ColumnState {
    ColumnState {
        name: name.into(),
        sql_type: sql_type.into(),
        nullable: false,
        primary_key: false,
        unique: None,
        default: default.map(str::to_owned),
        references: None,
        manual_key: false,
        key_name: None,
        generated: None,
    }
}

/// A table `t` whose column `m` is `sql_type`, and the types `enums`.
fn state(enums: Vec<EnumState>, sql_type: &str, default: Option<&str>) -> State {
    State {
        enums,
        tables: vec![TableState {
            name: "t".into(),
            columns: vec![column("m", sql_type, default), column("ms", "mood[]", None)],
            uniques: Vec::new(),
            indexes: Vec::new(),
            checks: Vec::new(),
        }],
        ..State::default()
    }
}

fn sql(ops: &[Operation]) -> String {
    ops.iter()
        .map(Operation::sql)
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_type_created_before_its_table_and_dropped_after() {
    let after = state(vec![mood(&["sad", "ok"])], "mood", None);
    let ops = diff(&State::default(), &after, &mut NoRename);
    assert_eq!(ops[0], Operation::CreateEnum(mood(&["sad", "ok"])));
    assert_eq!(ops[0].sql(), "CREATE TYPE \"mood\" AS ENUM ('sad', 'ok');");
    assert!(matches!(ops[1], Operation::CreateTable(_)));
    let ops = diff(&after, &State::default(), &mut NoRename);
    assert_eq!(ops.last(), Some(&Operation::DropEnum("mood".into())));
}

#[test]
fn labels_added_in_their_place() {
    let before = state(vec![mood(&["sad", "ok"])], "mood", None);
    let after = state(
        vec![mood(&["awful", "sad", "meh", "ok", "happy"])],
        "mood",
        None,
    );
    let text = sql(&diff(&before, &after, &mut NoRename));
    assert_eq!(
        text,
        "ALTER TYPE \"mood\" ADD VALUE 'awful' BEFORE 'sad';\n\
         ALTER TYPE \"mood\" ADD VALUE 'meh' AFTER 'sad';\n\
         ALTER TYPE \"mood\" ADD VALUE 'happy' AFTER 'ok';"
    );
}

#[test]
fn a_label_renamed_when_told() {
    let before = state(vec![mood(&["sad", "ok"])], "mood", None);
    let after = state(vec![mood(&["sad", "fine"])], "mood", None);
    let mut told = Renames(vec!["mood.ok=fine".into()]);
    let text = sql(&diff(&before, &after, &mut told));
    assert_eq!(text, "ALTER TYPE \"mood\" RENAME VALUE 'ok' TO 'fine';");
    // Not told: removed and added, so the type is replaced.
    let text = sql(&diff(&before, &after, &mut NoRename));
    assert!(text.starts_with(TO_COMPLETE), "{text}");
    assert!(text.contains("'ok' removed from `mood`"), "{text}");
}

#[test]
fn a_label_removed_replaces_the_type() {
    let before = state(vec![mood(&["sad", "ok", "happy"])], "mood", Some("'ok'"));
    let after = state(vec![mood(&["sad", "ok"])], "mood", Some("'ok'"));
    let text = sql(&diff(&before, &after, &mut NoRename));
    let expected = [
        "ALTER TYPE \"mood\" RENAME TO \"mood__old\";",
        "CREATE TYPE \"mood\" AS ENUM ('sad', 'ok');",
        "ALTER TABLE \"t\" ALTER COLUMN \"m\" DROP DEFAULT;",
        "ALTER TABLE \"t\" ALTER COLUMN \"m\" TYPE \"mood\" USING \"m\"::text::\"mood\";",
        "ALTER TABLE \"t\" ALTER COLUMN \"m\" SET DEFAULT 'ok';",
        "ALTER TABLE \"t\" ALTER COLUMN \"ms\" TYPE \"mood\"[] USING \"ms\"::text[]::\"mood\"[];",
        "DROP TYPE \"mood__old\";",
    ];
    let lines: Vec<&str> = text.lines().skip(1).collect();
    assert_eq!(lines, expected);
    assert!(text.starts_with(TO_COMPLETE), "{text}");
}

#[test]
fn a_new_order_replaces_the_type() {
    let before = state(vec![mood(&["sad", "ok"])], "mood", None);
    let after = state(vec![mood(&["ok", "sad"])], "mood", None);
    let text = sql(&diff(&before, &after, &mut NoRename));
    assert!(
        text.contains("the order of `mood`'s labels changes"),
        "{text}"
    );
}

#[test]
fn a_text_column_becoming_an_enum() {
    let types = vec![mood(&["sad", "ok"])];
    let before = state(types.clone(), "character varying(10)", Some("'ok'"));
    let after = state(types, "mood", Some("'ok'"));
    let text = sql(&diff(&before, &after, &mut NoRename));
    assert!(text.starts_with(TO_COMPLETE), "{text}");
    assert!(
        text.ends_with(
            "ALTER TABLE \"t\" ALTER COLUMN \"m\" DROP DEFAULT;\n\
             ALTER TABLE \"t\" ALTER COLUMN \"m\" TYPE mood USING \"m\"::text::mood;\n\
             ALTER TABLE \"t\" ALTER COLUMN \"m\" SET DEFAULT 'ok';"
        ),
        "{text}"
    );
    // And back: nothing to complete.
    let text = sql(&diff(&after, &before, &mut NoRename));
    assert!(!text.contains(TO_COMPLETE), "{text}");
}

#[test]
fn a_type_used_by_two_domains_is_the_first_ones() {
    let mut states = vec![
        state(vec![mood(&["sad"])], "mood", None),
        state(
            vec![
                mood(&["sad"]),
                EnumState {
                    name: "unit".into(),
                    labels: vec!["kg".into()],
                },
            ],
            "mood",
            None,
        ),
    ];
    assign(&mut states);
    assert_eq!(states[0].enums.len(), 1);
    assert_eq!(
        states[1].enums,
        [EnumState {
            name: "unit".into(),
            labels: vec!["kg".into()]
        }]
    );
}

#[test]
fn a_type_written_as_sql_and_used_is_not_dropped_silently() {
    let object = |sql: &str| crate::postgres::migrations::state::ObjectState {
        kind: "TYPE".into(),
        name: "mood".into(),
        sql: sql.into(),
    };
    let mut before = state(Vec::new(), "mood", None);
    before.objects = vec![object("CREATE TYPE mood AS ENUM ('sad');")];
    let mut after = before.clone();
    after.objects = vec![object("CREATE TYPE mood AS ENUM ('sad', 'ok');")];
    let text = sql(&diff(&before, &after, &mut NoRename));
    assert!(text.starts_with(TO_COMPLETE), "{text}");
    assert!(text.contains("columns use it"), "{text}");
}
