//! What is written: the migration files and the recorded state, domains
//! (their keys to each other split), the folder's index for the binary, an
//! existing database's schema.

use super::*;

#[test]
fn migrations_are_files_and_a_recorded_state() {
    let dir = folder("files", "library");
    let domain = |tables| Domain::new("library", dir.clone(), tables);

    let first = domain(vec![room()]);
    assert_eq!(
        pending_changes(std::slice::from_ref(&first), &mut NoRename)
            .unwrap()
            .len(),
        1
    );
    let written = make(std::slice::from_ref(&first), &mut NoRename, None).unwrap();
    assert_eq!(written.len(), 1);
    assert_eq!(written[0].name, "0001_initial");
    assert!(dir.join("0001_initial.sql").exists());
    assert!(dir.join("0001_initial.state.json").exists());
    // The state is what the models were: nothing is pending, and making
    // again writes nothing.
    assert_eq!(recorded_state(&first).unwrap(), State::of(&[room()]));
    assert!(
        pending_changes(std::slice::from_ref(&first), &mut NoRename)
            .unwrap()
            .is_empty()
    );
    assert!(make(&[first], &mut NoRename, None).unwrap().is_empty());

    // The models change: the next one is named after what it does, or as
    // it is told.
    let second = domain(vec![room(), shelf()]);
    let written = make(
        std::slice::from_ref(&second),
        &mut NoRename,
        Some("Shelves!"),
    )
    .unwrap();
    assert_eq!(written[0].name, "0002_shelves");
    assert_eq!(written[0].operations, ["create shelf", "key shelf.room_id"]);
    let wider = table(
        "room",
        vec![
            column("id", "bigint"),
            column("name", "text"),
            nullable(column("floor", "integer")),
        ],
    );
    let third = domain(vec![wider, shelf()]);
    let written = make(std::slice::from_ref(&third), &mut NoRename, None).unwrap();
    assert_eq!(written[0].name, "0003_add_room_floor");
    let names: Vec<String> = migrations_of(&third)
        .unwrap()
        .into_iter()
        .map(|m| m.name)
        .collect();
    assert_eq!(
        names,
        ["0001_initial", "0002_shelves", "0003_add_room_floor"]
    );
    let text = std::fs::read_to_string(dir.join("0003_add_room_floor.sql")).unwrap();
    assert_eq!(
        text,
        "-- zeste migration: library 0003_add_room_floor\n\n-- add room.floor\n\
         ALTER TABLE \"room\" ADD COLUMN \"floor\" integer;\n"
    );
}

/// Two domains whose models point to each other, and a third above both.
fn domains(test: &str) -> Vec<Domain> {
    // rooms: a room has a favourite book (a key that points up).
    let rooms = vec![table(
        "room",
        vec![
            column("id", "bigint"),
            nullable(key("best_id", "book", OnDelete::SetNull)),
        ],
    )];
    // books: a book is in a room.
    let books = vec![table(
        "book",
        vec![
            column("id", "bigint"),
            key("room_id", "room", OnDelete::Cascade),
        ],
    )];
    let loans = vec![table(
        "loan",
        vec![
            column("id", "bigint"),
            key("book_id", "book", OnDelete::Cascade),
        ],
    )];
    vec![
        Domain::new("loans", folder(test, "loans"), loans),
        Domain::new("rooms", folder(test, "rooms"), rooms),
        Domain::new("books", folder(test, "books"), books),
    ]
}

#[test]
fn domains_that_point_to_each_other_split_their_keys() {
    let domains = domains("circle");
    let written = make(&domains, &mut NoRename, None).unwrap();
    let names: Vec<String> = written
        .iter()
        .map(|w| format!("{} {}", w.domain, w.name))
        .collect();
    // Rooms and books each need the other's table: both create theirs
    // first, and add the key in a second migration. Loans only points
    // down: one migration, after the books.
    assert_eq!(
        names,
        [
            "loans 0001_initial",
            "rooms 0001_initial",
            "rooms 0002_keys",
            "books 0001_initial",
            "books 0002_keys",
        ]
    );
    let order: Vec<String> = ordered(&domains)
        .unwrap()
        .iter()
        .map(|m| format!("{} {}", m.domain, m.name))
        .collect();
    assert_eq!(
        order,
        [
            "rooms 0001_initial",
            "books 0001_initial",
            "loans 0001_initial",
            "rooms 0002_keys",
            "books 0002_keys",
        ]
    );
    let loans = &migrations_of(&domains[0]).unwrap()[0];
    assert_eq!(
        loans.depends,
        [("books".to_owned(), "0001_initial".to_owned())]
    );
    // The state between a domain's two migrations has no key yet; the last
    // one is the models'.
    assert_eq!(
        recorded_state(&domains[1]).unwrap(),
        State::of(&domains[1].tables)
    );

    // Later, a key to a table that is already there waits for nothing:
    // after whatever its domain has.
    let mut later = domains.clone();
    later[0].tables = vec![table(
        "loan",
        vec![
            column("id", "bigint"),
            key("book_id", "book", OnDelete::Cascade),
            nullable(key("room_id", "room", OnDelete::SetNull)),
        ],
    )];
    let written = make(&later, &mut NoRename, None).unwrap();
    assert_eq!(written.len(), 1);
    let loans = migrations_of(&later[0]).unwrap().pop().unwrap();
    assert_eq!(loans.name, "0002_changes");
    assert_eq!(
        loans.depends,
        [("rooms".to_owned(), "0002_keys".to_owned())]
    );
}

/// Of two domains that point to each other, one made again alone would
/// come after the other, which comes after it: refused, nothing written.
#[test]
fn a_circle_is_not_written() {
    let domains = domains("remade");
    make(&domains, &mut NoRename, None).unwrap();
    let books = &domains[2].dir;
    std::fs::remove_dir_all(books).unwrap();
    let refused = make(&domains, &mut NoRename, None).unwrap_err().to_string();
    let expected = "nothing is written: these migrations depend on each other in a circle: \
                    books 0001_initial on rooms 0002_keys on books 0001_initial. Their tables point \
                    to each other: delete the migrations of books and rooms that no database has, \
                    and make them together";
    assert!(refused.contains(expected), "{refused}");
    assert!(!books.exists());

    std::fs::remove_dir_all(&domains[1].dir).unwrap();
    make(&domains, &mut NoRename, None).unwrap();
    assert_eq!(ordered(&domains).unwrap().len(), 5);
}

#[test]
fn the_folder_has_an_index_for_the_binary() {
    let dir = folder("index", "library");
    let domain = Domain::new("library", dir.clone(), vec![room()]);
    let domains = std::slice::from_ref(&domain);
    make(domains, &mut NoRename, None).unwrap();
    let index = std::fs::read_to_string(dir.join(INDEX)).unwrap();
    assert_eq!(
        index,
        "// The migrations of this folder, for the binary: written by `make`, not by hand.\n\
         (\n    &[\n        (\"0001_initial\", include_str!(\"0001_initial.sql\")),\n    ],\n    \
         include_str!(\"0001_initial.state.json\"),\n)\n"
    );
    assert!(stale_indexes(domains).unwrap().is_empty());

    // A migration written by hand is not in it: `check` says so, and
    // making again (even with nothing to make) puts it there.
    std::fs::copy(
        dir.join("0001_initial.state.json"),
        dir.join("0002_fill.state.json"),
    )
    .unwrap();
    std::fs::write(
        dir.join("0002_fill.sql"),
        "-- zeste migration: library 0002_fill\nUPDATE room SET name = 'x';\n",
    )
    .unwrap();
    assert_eq!(stale_indexes(domains).unwrap(), ["library"]);
    assert!(make(domains, &mut NoRename, None).unwrap().is_empty());
    assert!(stale_indexes(domains).unwrap().is_empty());
    let index = std::fs::read_to_string(dir.join(INDEX)).unwrap();
    assert!(index.contains("0002_fill.sql") && index.contains("0002_fill.state.json"));

    // What the binary has is what it applies, whatever the folder says:
    // here a binary built before `0002_fill` was written.
    let sql: &'static str = Box::leak(
        std::fs::read_to_string(dir.join("0001_initial.sql"))
            .unwrap()
            .into_boxed_str(),
    );
    let state: &'static str = Box::leak(
        std::fs::read_to_string(dir.join("0001_initial.state.json"))
            .unwrap()
            .into_boxed_str(),
    );
    let embedded: &'static [(&'static str, &'static str)] =
        Box::leak(vec![("0001_initial", sql)].into_boxed_slice());
    let built = Domain::embedded("library", dir.clone(), (embedded, state), vec![room()]);
    let names: Vec<String> = migrations_of(&built)
        .unwrap()
        .into_iter()
        .map(|m| m.name)
        .collect();
    assert_eq!(names, ["0001_initial"]);
    assert_eq!(written(&built).unwrap().len(), 2);
    assert!(unmigrated(std::slice::from_ref(&built)).unwrap().is_empty());
    // And a binary whose models are ahead of its migrations knows it.
    let ahead = Domain::embedded("library", dir, (embedded, state), vec![room(), shelf()]);
    assert_eq!(unmigrated(&[ahead]).unwrap(), ["library"]);
}

/// `check` in a binary away from its source tree (an image): the models are
/// compared with the migrations compiled in, not with a folder that is not
/// there.
#[tokio::test]
async fn check_without_the_source_tree() {
    let dir = folder("away", "library");
    let made = Domain::new("library", dir.clone(), vec![room()]);
    make(std::slice::from_ref(&made), &mut NoRename, None).unwrap();
    let read = |name: &str| -> &'static str {
        let text = std::fs::read_to_string(dir.join(name)).unwrap();
        Box::leak(text.into_boxed_str())
    };
    let embedded: &'static [(&'static str, &'static str)] =
        Box::leak(vec![("0001_initial", read("0001_initial.sql"))].into_boxed_slice());
    let state = read("0001_initial.state.json");
    std::fs::remove_dir_all(&dir).unwrap();

    let check = ["check".to_owned()];
    let built = Domain::embedded("library", dir.clone(), (embedded, state), vec![room()]);
    zeste_db::migrations::run(&[built], &[], &check)
        .await
        .unwrap();
    let ahead = Domain::embedded("library", dir, (embedded, state), vec![room(), shelf()]);
    let refused = zeste_db::migrations::run(&[ahead], &[], &check)
        .await
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("the migrations compiled in are behind the models, for: library"),
        "{refused}"
    );
}

/// What a database that zeste did not make has, and its models can say: a
/// key the inserts give, under its own name; a generated column; a key
/// checked at commit and without an index; a uniqueness where nulls are
/// equal; an extension and a type, made before the tables.
#[test]
fn what_an_existing_database_has_is_written() {
    let day = ColumnDef {
        primary_key: true,
        manual_key: true,
        key_name: Some("old_day_pkey"),
        ..ColumnDef::new("day", "date")
    };
    let hash = ColumnDef {
        generated: Some("md5(label)"),
        ..nullable(ColumnDef::new("hash", "text"))
    };
    let mut reference = Reference::new("room", "id", OnDelete::NoAction);
    reference.deferred = true;
    reference.unindexed = true;
    let room_id = ColumnDef {
        references: Some(reference),
        ..column("room_id", "bigint")
    };
    let mut calendar = table(
        "calendar",
        vec![day, ColumnDef::new("label", "text"), hash, room_id],
    );
    calendar.primary_key = "day";
    calendar.uniques = Box::leak(Box::new([UniqueDef {
        name: Some("calendar_label_room_key"),
        columns: &["label", "room_id"],
        nulls_not_distinct: true,
    }]));
    let domain = Domain::new(
        "calendar",
        folder("existing", "calendar"),
        vec![calendar, room()],
    )
    .extension("pg_trgm")
    .object("TYPE", "mood", "CREATE TYPE \"mood\" AS ENUM ('ok');");
    let sql: Vec<String> = diff(&State::default(), &State::of_domain(&domain), &mut NoRename)
        .iter()
        .map(Operation::sql)
        .collect();
    assert_eq!(sql[0], "CREATE EXTENSION IF NOT EXISTS \"pg_trgm\";");
    assert_eq!(sql[1], "CREATE TYPE \"mood\" AS ENUM ('ok');");
    let all = sql.join("\n");
    assert!(
        all.contains("\"day\" date CONSTRAINT \"old_day_pkey\" PRIMARY KEY,"),
        "{all}"
    );
    assert!(all.contains("\"hash\" text GENERATED ALWAYS AS (md5(label)) STORED"));
    assert!(all.contains("UNIQUE NULLS NOT DISTINCT (\"label\", \"room_id\")"));
    assert!(all.contains(
        "FOREIGN KEY (\"room_id\") REFERENCES \"room\" (\"id\") DEFERRABLE INITIALLY DEFERRED;"
    ));
    assert!(!all.contains("calendar_room_id_idx"), "{all}");
    // An old state without these fields reads as before.
    let old: State = serde_json::from_str(r#"{"tables": []}"#).unwrap();
    assert!(old.extensions.is_empty() && old.objects.is_empty());
}
