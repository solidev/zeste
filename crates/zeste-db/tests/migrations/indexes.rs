//! Indexes, uniqueness and conditions, part of the schema; an index after a
//! renamed column; names too long or given twice.

use super::*;

fn with_extras(
    mut table: Table,
    indexes: Vec<IndexDef>,
    uniques: Vec<UniqueDef>,
    checks: Vec<CheckDef>,
) -> Table {
    table.indexes = Box::leak(indexes.into_boxed_slice());
    table.uniques = Box::leak(uniques.into_boxed_slice());
    table.checks = Box::leak(checks.into_boxed_slice());
    table
}

fn on(columns: &'static [&'static str]) -> IndexDef {
    IndexDef {
        name: None,
        columns,
        unique: false,
        sql: None,
        condition: None,
        vector: None,
    }
}

#[test]
fn indexes_uniqueness_and_conditions_are_part_of_the_schema() {
    let plain = State::of(&[shelf()]);
    let declared = with_extras(
        shelf(),
        vec![
            on(&["title"]),
            IndexDef {
                name: Some("shelf_title_lower"),
                columns: &[],
                unique: true,
                sql: Some("(lower(title)) WHERE room_id IS NOT NULL"),
                condition: None,
                vector: None,
            },
        ],
        vec![UniqueDef {
            name: None,
            columns: &["room_id", "title"],
            nulls_not_distinct: false,
        }],
        vec![CheckDef {
            name: "shelf_title_not_empty",
            sql: "title <> ''",
        }],
    );
    let after = State::of(&[declared]);
    let ops = diff(&plain, &after, &mut NoRename);
    assert_eq!(
        summaries(&ops),
        [
            "unique shelf (room_id, title)",
            "index shelf (title)",
            "index shelf shelf_title_lower",
            "check shelf shelf_title_not_empty",
        ]
    );
    assert_eq!(
        statements(&ops),
        [
            "ALTER TABLE \"shelf\" ADD CONSTRAINT \"shelf_room_id_title_key\" UNIQUE \
             (\"room_id\", \"title\");",
            "CREATE INDEX \"shelf_title_idx\" ON \"shelf\" (\"title\");",
            // Written by hand: as it is.
            "CREATE UNIQUE INDEX \"shelf_title_lower\" ON \"shelf\" (lower(title)) WHERE room_id \
             IS NOT NULL;",
            "ALTER TABLE \"shelf\" ADD CONSTRAINT \"shelf_title_not_empty\" CHECK (title <> '');",
        ]
    );
    // A table that is new gets them after it is created.
    let ops = diff(&State::default(), &after, &mut NoRename);
    assert_eq!(summaries(&ops)[0], "create shelf");
    assert_eq!(ops.len(), 6);

    // What changes is dropped first, then made again: the name is free.
    let changed = with_extras(
        shelf(),
        vec![
            IndexDef {
                name: Some("shelf_by_title"),
                ..on(&["title"])
            },
            IndexDef {
                name: Some("shelf_title_lower"),
                columns: &[],
                unique: false,
                sql: Some("(lower(title))"),
                condition: None,
                vector: None,
            },
        ],
        vec![],
        vec![CheckDef {
            name: "shelf_title_filled",
            sql: "title <> ''",
        }],
    );
    assert_eq!(
        statements(&diff(&after, &State::of(&[changed]), &mut NoRename)),
        [
            "ALTER TABLE \"shelf\" DROP CONSTRAINT \"shelf_room_id_title_key\";",
            "DROP INDEX \"shelf_title_lower\";",
            "ALTER INDEX \"shelf_title_idx\" RENAME TO \"shelf_by_title\";",
            "CREATE INDEX \"shelf_title_lower\" ON \"shelf\" (lower(title));",
            "ALTER TABLE \"shelf\" RENAME CONSTRAINT \"shelf_title_not_empty\" TO \
             \"shelf_title_filled\";",
        ]
    );
}

/// A partial unique index on columns (`#[unique(on(..), where = "…",
/// index)]`): made with its condition, dropped and made again when the
/// condition changes.
#[test]
fn a_partial_unique_index_keeps_its_condition() {
    let partial = |condition| IndexDef {
        name: Some("shelf_one_per_room"),
        unique: true,
        condition: Some(condition),
        ..on(&["room_id", "title"])
    };
    let with = |condition| {
        State::of(&[with_extras(
            shelf(),
            vec![partial(condition)],
            vec![],
            vec![],
        )])
    };
    let before = State::of(&[shelf()]);
    let after = with("room_id IS NOT NULL");
    assert_eq!(
        statements(&diff(&before, &after, &mut NoRename)),
        [
            "CREATE UNIQUE INDEX \"shelf_one_per_room\" ON \"shelf\" (\"room_id\", \"title\") \
          WHERE room_id IS NOT NULL;"
        ]
    );
    assert!(diff(&after, &with("room_id IS NOT NULL"), &mut NoRename).is_empty());
    assert_eq!(
        statements(&diff(&after, &with("title <> ''"), &mut NoRename)),
        [
            "DROP INDEX \"shelf_one_per_room\";",
            "CREATE UNIQUE INDEX \"shelf_one_per_room\" ON \"shelf\" (\"room_id\", \"title\") \
             WHERE title <> '';",
        ]
    );
}

/// A key's index made or dropped (`unindexed`, a key that is unique and
/// names an index of its own): the key itself stays.
#[test]
fn a_key_gains_or_loses_its_index_alone() {
    let with = |unindexed, name| {
        let mut reference = Reference::new("room", "id", OnDelete::SetNull);
        (reference.unindexed, reference.index) = (unindexed, name);
        let room_id = ColumnDef {
            references: Some(reference),
            ..nullable(column("room_id", "bigint"))
        };
        State::of(&[table("shelf", vec![column("id", "bigint"), room_id])])
    };
    let (without, own) = (with(true, None), with(false, Some("shelf_room")));
    assert_eq!(
        statements(&diff(&without, &own, &mut NoRename)),
        ["CREATE INDEX \"shelf_room\" ON \"shelf\" (\"room_id\");"]
    );
    assert_eq!(
        statements(&diff(&own, &without, &mut NoRename)),
        ["DROP INDEX \"shelf_room\";"]
    );
    // Without an index, the name it would have is nothing to rename.
    assert!(diff(&without, &with(true, Some("shelf_room")), &mut NoRename).is_empty());
}

#[test]
fn an_index_follows_a_renamed_column() {
    let before = State::of(&[with_extras(
        shelf(),
        vec![IndexDef {
            name: Some("shelf_by_title"),
            ..on(&["title"])
        }],
        vec![],
        vec![],
    )]);
    let renamed = table(
        "shelf",
        vec![
            column("id", "bigint"),
            column("label", "character varying(50)"),
            nullable(key("room_id", "room", OnDelete::SetNull)),
        ],
    );
    let after = State::of(&[with_extras(
        renamed,
        vec![IndexDef {
            name: Some("shelf_by_title"),
            ..on(&["label"])
        }],
        vec![],
        vec![],
    )]);
    let ops = diff(
        &before,
        &after,
        &mut Renames(vec!["shelf.title=label".to_owned()]),
    );
    // The index is on the column, whatever it is called: nothing to do.
    assert_eq!(summaries(&ops), ["rename shelf.title to label"]);
}

#[test]
fn two_things_cannot_have_one_name() {
    let twice = with_extras(
        shelf(),
        vec![
            IndexDef {
                name: Some("by_title"),
                ..on(&["title"])
            },
            IndexDef {
                name: Some("by_title"),
                ..on(&["title", "room_id"])
            },
        ],
        vec![],
        vec![],
    );
    let domain = Domain::new("library", folder("clash", "library"), vec![twice]);
    assert_eq!(
        clashes(std::slice::from_ref(&domain)),
        ["shelf has two constraints or indexes named `by_title`"]
    );
    let refused = make(&[domain], &mut NoRename, None).unwrap_err();
    assert!(refused.to_string().contains("by_title"), "{refused}");
}

/// PostgreSQL cuts a name at 63 bytes, silently. zeste cuts the names it
/// writes itself, and two of them may then be the same; a name a model
/// gives is not cut. Both are said, for `zeste check` to refuse.
#[test]
fn names_too_long_or_twice_the_same() {
    let fine = State::of(&[table(
        "shelf",
        vec![
            column("id", "bigint"),
            key("room_id", "room", OnDelete::Cascade),
        ],
    )]);
    assert_eq!(fine.name_problems(), Vec::<String>::new());

    // Two keys whose names differ after the 63rd byte only.
    let long = "a_table_with_a_name_that_is_long_enough_to_fill_the_place";
    let cut = State::of(&[table(
        long,
        vec![
            column("id", "bigint"),
            key("first_owner_id", "room", OnDelete::Cascade),
            key("first_owner_id_before", "room", OnDelete::Cascade),
        ],
    )]);
    let problems = cut.name_problems();
    assert_eq!(problems.len(), 2, "{problems:#?}");
    assert!(problems[0].starts_with("two constraints of a table would be named"));
    assert!(problems[1].starts_with("two indexes would be named"));

    // A name the model gives, longer than PostgreSQL keeps.
    let mut named = table(
        "shelf",
        vec![column("id", "bigint"), column("title", "text")],
    );
    named.indexes = Box::leak(Box::new([IndexDef {
        name: Some("shelf_title_an_index_whose_name_is_much_longer_than_the_sixty_three_bytes"),
        columns: &["title"],
        unique: false,
        sql: None,
        condition: None,
        vector: None,
    }]));
    let problems = State::of(&[named]).name_problems();
    assert_eq!(problems.len(), 1, "{problems:#?}");
    assert!(
        problems[0].contains("PostgreSQL cuts a name at 63"),
        "{problems:#?}"
    );
}

/// A function declared by its signature (`Domain::function`) whose SQL
/// does not create a function of that name: said, for `zeste check`.
#[test]
fn a_function_is_created_by_its_sql() {
    let folded = zeste_query::func::SqlFunction {
        name: "folded",
        arguments: &["text"],
        returns: "text",
    };
    let made = |sql: &str| {
        Domain::new("library", folder("functions", "library"), vec![shelf()]).function(folded, sql)
    };
    let right = made("CREATE FUNCTION folded(text) RETURNS text LANGUAGE sql AS $$ SELECT $1 $$;");
    assert!(clashes(&[right]).is_empty());
    let wrong = made("CREATE FUNCTION fold(text) RETURNS text LANGUAGE sql AS $$ SELECT $1 $$;");
    assert_eq!(
        clashes(&[wrong]),
        [
            "the domain library's function `folded(text)`: its SQL does not create a function `folded`"
        ]
    );
}

/// A pgvector index (`#[index(hnsw(..))]`): zeste writes its SQL and names
/// it after its column and method; one on a column without a dimension
/// is on the column cast to one, partial.
#[test]
fn a_vector_index_is_written_by_zeste() {
    use zeste_query::VectorIndexDef;
    let hnsw = IndexDef {
        name: None,
        columns: &[],
        unique: false,
        sql: None,
        condition: None,
        vector: Some(VectorIndexDef {
            method: "hnsw",
            column: "title",
            ops: "vector_cosine_ops",
            type_name: "vector",
            dimensions: None,
            with: &[("m", 16), ("ef_construction", 64)],
        }),
    };
    let ivfflat = IndexDef {
        name: Some("shelf_small"),
        condition: Some("model = 'small'"),
        vector: Some(VectorIndexDef {
            method: "ivfflat",
            column: "title",
            ops: "halfvec_l2_ops",
            type_name: "halfvec",
            dimensions: Some(1024),
            with: &[("lists", 100)],
        }),
        ..hnsw
    };
    let after = State::of(&[with_extras(shelf(), vec![hnsw, ivfflat], vec![], vec![])]);
    let made = statements(&diff(&State::of(&[shelf()]), &after, &mut NoRename));
    assert_eq!(
        made,
        [
            "CREATE INDEX \"shelf_title_hnsw_idx\" ON \"shelf\" USING hnsw (\"title\" \
             vector_cosine_ops) WITH (m = 16, ef_construction = 64);",
            "CREATE INDEX \"shelf_small\" ON \"shelf\" USING ivfflat \
             ((\"title\"::halfvec(1024)) halfvec_l2_ops) WITH (lists = 100) WHERE model = 'small';",
        ]
    );
}
