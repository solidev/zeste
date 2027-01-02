//! Renames: asked, not guessed; a name that changes is a rename, and a
//! renamed table takes its constraints along.

use super::*;

#[test]
fn a_rename_is_a_question() {
    let before = State::of(&[shelf(), room()]);
    let renamed = table(
        "shelf",
        vec![
            column("id", "bigint"),
            column("name", "character varying(50)"),
            nullable(key("room_id", "room", OnDelete::SetNull)),
        ],
    );
    let after = State::of(&[renamed, room()]);

    // Not renamed: the column is dropped, and a new required one added,
    // which someone must fill.
    let ops = diff(&before, &after, &mut NoRename);
    assert_eq!(summaries(&ops), ["add shelf.name", "drop shelf.title"]);
    assert!(ops[0].sql().contains(TO_COMPLETE));

    // Renamed: one statement, and no data lost.
    let mut ask = Renames(vec!["shelf.title=name".to_owned()]);
    let ops = diff(&before, &after, &mut ask);
    assert_eq!(
        ops.iter().map(Operation::sql).collect::<Vec<_>>(),
        [r#"ALTER TABLE "shelf" RENAME COLUMN "title" TO "name";"#]
    );

    // It is only asked of a column that could be the same: same type.
    struct Asked(Vec<String>);
    impl Ask for Asked {
        fn renamed_table(&mut self, from: &str, to: &str) -> bool {
            self.0.push(format!("{from}={to}"));
            false
        }
        fn renamed_column(&mut self, table: &str, from: &str, to: &str) -> bool {
            self.0.push(format!("{table}.{from}={to}"));
            false
        }
    }
    let retyped = table(
        "shelf",
        vec![
            column("id", "bigint"),
            column("pages", "integer"),
            nullable(key("room_id", "room", OnDelete::SetNull)),
        ],
    );
    let mut asked = Asked(Vec::new());
    diff(&before, &after, &mut asked);
    diff(&before, &State::of(&[retyped, room()]), &mut asked);
    assert_eq!(asked.0, ["shelf.title=name"]);

    // A table too, when its columns are the same.
    let hall = table("hall", vec![column("id", "bigint"), column("name", "text")]);
    let in_hall = table(
        "shelf",
        vec![
            column("id", "bigint"),
            column("title", "character varying(50)"),
            nullable(key("room_id", "hall", OnDelete::SetNull)),
        ],
    );
    let after = State::of(&[in_hall, hall]);
    let mut ask = Renames(vec!["room=hall".to_owned()]);
    // The shelf's key follows the table: nothing to do for it.
    assert_eq!(
        summaries(&diff(&before, &after, &mut ask)),
        ["rename room to hall"]
    );
    // Not said to be a rename: a table dropped, another created, and the
    // key moved from one to the other.
    assert_eq!(
        summaries(&diff(&before, &after, &mut NoRename)),
        [
            "drop key shelf.room_id",
            "create hall",
            "drop room",
            "key shelf.room_id"
        ]
    );
}

#[test]
fn a_name_that_changes_is_a_rename() {
    // The model takes the names a database already has, or gives them up:
    // nothing is dropped, the constraint and its index change name.
    let before = State::of(&[shelf(), room()]);
    let named = table(
        "shelf",
        vec![
            column("id", "bigint"),
            ColumnDef {
                unique: true,
                unique_name: Some("shelf_title_3e14_uniq"),
                ..column("title", "character varying(50)")
            },
            nullable(ColumnDef {
                references: Some(Reference {
                    name: Some("shelf_room_id_4c80_fk_room_id"),
                    index: Some("shelf_room_id_4c80"),
                    ..Reference::new("room", "id", OnDelete::SetNull)
                }),
                ..column("room_id", "bigint")
            }),
        ],
    );
    let after = State::of(&[named, room()]);
    assert_eq!(
        statements(&diff(&before, &after, &mut NoRename)),
        [
            "ALTER TABLE \"shelf\" ADD CONSTRAINT \"shelf_title_3e14_uniq\" UNIQUE (\"title\");",
            "ALTER TABLE \"shelf\" RENAME CONSTRAINT \"shelf_room_id_fkey\" TO \
             \"shelf_room_id_4c80_fk_room_id\";",
            "ALTER INDEX \"shelf_room_id_idx\" RENAME TO \"shelf_room_id_4c80\";",
        ]
    );
    // And back: the uniqueness goes by the name it has.
    assert_eq!(
        statements(&diff(&after, &before, &mut NoRename)),
        [
            "ALTER TABLE \"shelf\" DROP CONSTRAINT \"shelf_title_3e14_uniq\";",
            "ALTER TABLE \"shelf\" RENAME CONSTRAINT \"shelf_room_id_4c80_fk_room_id\" TO \
             \"shelf_room_id_fkey\";",
            "ALTER INDEX \"shelf_room_id_4c80\" RENAME TO \"shelf_room_id_idx\";",
        ]
    );
}

#[test]
fn a_renamed_table_takes_its_constraints_along() {
    // The database keeps a constraint's name when its table is renamed:
    // the names zeste gave follow, so that the next migration finds them.
    let before = State::of(&[shelf(), room()]);
    let mut book = shelf();
    book.name = "book";
    let after = State::of(&[book, room()]);
    let ops = diff(&before, &after, &mut Renames(vec!["shelf=book".to_owned()]));
    assert_eq!(
        statements(&ops),
        [
            "ALTER TABLE \"shelf\" RENAME TO \"book\";",
            "ALTER TABLE \"book\" RENAME CONSTRAINT \"shelf_room_id_fkey\" TO \"book_room_id_fkey\";",
            "ALTER INDEX \"shelf_room_id_idx\" RENAME TO \"book_room_id_idx\";",
        ]
    );
}

/// `make --rename`, on a command line: one that nothing matches is told,
/// and nothing is written: the column it meant would be dropped.
#[tokio::test]
async fn a_rename_that_matches_nothing_is_refused() {
    let dir = folder("unused_rename", "library");
    let domain = |column_name: &'static str| {
        let columns = vec![column("id", "bigint"), column(column_name, "text")];
        Domain::new("library", dir.clone(), vec![table("room", columns)])
    };
    make(&[domain("name")], &mut NoRename, None).unwrap();
    let make = async |rename: &str| {
        let args = ["make", "--rename", rename].map(str::to_owned);
        zeste_db::migrations::run(&[domain("title")], &[], &args).await
    };

    for wrong in ["room.nom=title", "name=title", "hall.name=title"] {
        let refused = make(wrong).await.unwrap_err().to_string();
        assert!(
            refused.contains(&format!(
                "nothing is renamed so: {wrong}. Nothing was written."
            )),
            "{refused}"
        );
    }
    let second = || {
        let files = std::fs::read_dir(&dir).unwrap();
        let mut files = files.map(|file| file.unwrap().path());
        let path = files.find(|path| {
            path.to_string_lossy().ends_with(".sql") && path.to_string_lossy().contains("0002")
        })?;
        Some(std::fs::read_to_string(path).unwrap())
    };
    assert_eq!(second(), None);

    // The new name may have its table too.
    make("room.name=room.title").await.unwrap();
    assert!(second().unwrap().contains("RENAME COLUMN"));
}
