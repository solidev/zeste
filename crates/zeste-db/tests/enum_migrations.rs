//! Enumerated types through their migrations, on PostgreSQL: created
//! before the table, a label added in a migration of its own then used by
//! the next as a default, a label renamed with its rows, a label removed
//! refused while a row holds it.
//!
//! Runs when `ZESTE_TEST_DATABASE_URL` is set.
#![cfg(feature = "postgres")]

use std::path::PathBuf;

use zeste_db::Db;
use zeste_db::migrations::{Domain, NoRename, Renames, TO_COMPLETE, clashes, make, migrate};
use zeste_query::{Choices, ColumnDef, Table};

/// The table `pet` whose column `mood` has the labels `labels`, with a
/// default.
fn pets(labels: &[&'static str], default: Option<&'static str>) -> Vec<Table> {
    let values: Vec<(&'static str, &'static str)> = labels.iter().map(|l| (*l, *l)).collect();
    let columns = vec![
        ColumnDef {
            primary_key: true,
            ..ColumnDef::new("id", "bigint")
        },
        ColumnDef {
            enum_type: Some("pet_mood"),
            choices: Some(Choices {
                values: Box::leak(values.into_boxed_slice()),
                open: false,
            }),
            default,
            ..ColumnDef::new("mood", "pet_mood")
        },
    ];
    vec![Table::new("pet", Box::leak(columns.into_boxed_slice()))]
}

fn folder(test: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("enum_migrations")
        .join(test);
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

async fn moods(db: &Db) -> Vec<String> {
    let rows: Vec<(String,)> = db
        .query_sql("SELECT mood::text FROM pet ORDER BY pet.mood, pet.id", &[])
        .await
        .unwrap();
    rows.into_iter().map(|r| r.0).collect()
}

#[tokio::test]
async fn labels_added_renamed_and_removed() {
    let Some(url) = zeste_db::testing::database_url() else {
        return;
    };
    let db = Db::connect_fresh_schema(&url, "zeste_enum_migrations")
        .await
        .unwrap();
    let dir = folder("labels");
    let domain = |tables| vec![Domain::new("pets", dir.clone(), tables)];

    // Created, then its table.
    let first = domain(pets(&["sad", "ok"], None));
    let written = make(&first, &mut NoRename, None).unwrap();
    assert_eq!(
        written[0].operations,
        ["create type pet_mood", "create pet"]
    );
    migrate(&db, &first, false).await.unwrap();
    db.batch_execute("INSERT INTO pet (mood) VALUES ('sad'), ('ok')")
        .await
        .unwrap();

    // A label added, and the default set to it: two migrations, the label
    // committed before the default uses it.
    let second = domain(pets(&["sad", "ok", "happy"], Some("'happy'")));
    let written = make(&second, &mut NoRename, None).unwrap();
    let names: Vec<&str> = written.iter().map(|w| w.name.as_str()).collect();
    assert_eq!(names, ["0002_pet_mood_labels", "0003_default_of_pet_mood"]);
    migrate(&db, &second, false).await.unwrap();
    db.batch_execute("INSERT INTO pet DEFAULT VALUES")
        .await
        .unwrap();
    assert_eq!(moods(&db).await, ["sad", "ok", "happy"]);

    // A label renamed: its rows follow.
    let third = domain(pets(&["sad", "fine", "happy"], Some("'happy'")));
    let mut told = Renames(vec!["pet_mood.ok=fine".into()]);
    make(&third, &mut told, None).unwrap();
    migrate(&db, &third, false).await.unwrap();
    assert_eq!(moods(&db).await, ["sad", "fine", "happy"]);

    // A label removed: written, to complete; once completed, refused
    // while a row holds the label, then applied.
    let fourth = domain(pets(&["sad", "fine"], Some("'fine'")));
    let written = make(&fourth, &mut NoRename, None).unwrap();
    assert!(written[0].to_complete);
    let path = &written[0].path;
    let text = std::fs::read_to_string(path).unwrap();
    let completed: Vec<&str> = text
        .lines()
        .filter(|l| !l.starts_with(TO_COMPLETE))
        .collect();
    std::fs::write(path, completed.join("\n")).unwrap();
    let refused = migrate(&db, &fourth, false)
        .await
        .expect_err("a row holds happy");
    assert!(refused.to_string().contains("happy"), "{refused}");
    // Nothing of it was applied.
    assert_eq!(moods(&db).await, ["sad", "fine", "happy"]);
    db.batch_execute("DELETE FROM pet WHERE mood = 'happy'")
        .await
        .unwrap();
    migrate(&db, &fourth, false).await.unwrap();
    assert_eq!(moods(&db).await, ["sad", "fine"]);
    db.batch_execute("INSERT INTO pet DEFAULT VALUES")
        .await
        .unwrap();
    assert_eq!(moods(&db).await, ["sad", "fine", "fine"]);
}

#[test]
fn one_type_two_lists_is_a_clash() {
    let dir = folder("clash");
    let domains = [
        Domain::new("a", dir.join("a"), pets(&["sad", "ok"], None)),
        Domain::new("b", dir.join("b"), pets(&["sad"], None)),
    ];
    let found = clashes(&domains);
    assert!(
        found
            .iter()
            .any(|c| c.contains("the enumerated type pet_mood is given two lists")),
        "{found:?}"
    );
}
