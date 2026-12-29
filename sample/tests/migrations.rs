//! Migrations on PostgreSQL: made from the railway's models in folders of
//! their own, applied to an empty database, then followed as the models
//! change. (The application's real migrations, those compiled into it, are
//! what every other test builds its database with; see `schema.rs`. See
//! `common/mod.rs` for the environment variable.)

mod common;

use std::path::PathBuf;

use zeste::migrations::{
    Domain, NoRename, Renames, TO_COMPLETE, make, migrate, migrate_fake_initial, status,
};
use zeste::prelude::*;
use zeste::schema::{ColumnDef, Table};

/// The railway's five domains, their migrations in an empty folder of the
/// test's own: nothing is compiled in, so they are read from there.
fn domains(test: &str) -> Vec<Domain> {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("migrations")
        .join(test);
    let _ = std::fs::remove_dir_all(&dir);
    sample::app()
        .migrations()
        .iter()
        .map(|domain| Domain::new(&domain.name, dir.join(&domain.name), domain.tables.clone()))
        .collect()
}

async fn fresh(schema: &str) -> Option<Db> {
    common::fresh(schema).await
}

/// The same table with its columns changed.
fn changed(table: &Table, change: impl FnOnce(&mut Vec<ColumnDef>)) -> Table {
    let mut columns = table.columns.to_vec();
    change(&mut columns);
    Table {
        columns: Box::leak(columns.into_boxed_slice()),
        ..*table
    }
}

#[tokio::test]
async fn an_empty_database_is_built_by_the_migrations() {
    let Some(db) = fresh("migrations_initial").await else {
        return;
    };
    let domains = domains("initial");
    let written = make(&domains, &mut NoRename, None).unwrap();
    assert!(written.iter().all(|w| !w.to_complete));

    // Applied in an order the domains' keys allow, whatever the order the
    // domains are given in.
    // What `serve` says before it listens: migrations not applied.
    let said = zeste::cli::database_problems(&db, &domains).await;
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].starts_with(&format!("{} migrations are not applied", written.len())),
        "{said:?}"
    );
    let applied = migrate(&db, &domains, false).await.unwrap();
    assert_eq!(applied.len(), written.len());
    assert!(
        zeste::cli::database_problems(&db, &domains)
            .await
            .is_empty()
    );
    // And a database that does not answer.
    let nowhere = Db::connect("postgres://zeste:zeste@127.0.0.1:9/none").unwrap();
    let said = zeste::cli::database_problems(&nowhere, &domains).await;
    assert!(
        said[0].starts_with("the database does not answer"),
        "{said:?}"
    );
    let position = |domain: &str| applied.iter().position(|(d, _)| d == domain).unwrap();
    assert!(position("network") < position("fleet"));
    assert!(position("accounts") < position("booking"));

    // The database is what the models describe, and holds the seed data:
    // every key and default is there.
    assert_eq!(
        db.check_schema(&sample::app().schema()).await.unwrap(),
        vec![]
    );
    // With every index and constraint the models declare, under the names
    // the migrations gave them.
    assert_eq!(
        db.check_constraints(&sample::app().schema()).await.unwrap(),
        vec![]
    );
    db.batch_execute(include_str!("../seed.sql")).await.unwrap();

    // Nothing is applied twice.
    assert!(migrate(&db, &domains, false).await.unwrap().is_empty());
    assert!(
        status(&db, &domains)
            .await
            .unwrap()
            .iter()
            .all(|s| s.applied && !s.changed)
    );
}

#[tokio::test]
async fn a_database_that_has_the_tables_only_records_them() {
    let Some(db) = fresh("migrations_fake").await else {
        return;
    };
    let domains = domains("fake");
    make(&domains, &mut NoRename, None).unwrap();
    // Looking at a database writes nothing in it, not even the record.
    assert!(
        status(&db, &domains)
            .await
            .unwrap()
            .iter()
            .all(|s| !s.applied)
    );
    let tables: Vec<(i64,)> = db
        .query_sql(
            "SELECT count(*) FROM pg_tables WHERE schemaname = current_schema()",
            &[],
        )
        .await
        .unwrap();
    assert_eq!(tables, vec![(0,)]);
    // Taking over a database something else created: nothing is run.
    let recorded = migrate(&db, &domains, true).await.unwrap();
    assert!(!recorded.is_empty());
    let tables: Vec<(String,)> = db
        .query_sql(
            "SELECT tablename::text FROM pg_tables WHERE schemaname = current_schema()",
            &[],
        )
        .await
        .unwrap();
    assert_eq!(tables, vec![("zeste_migrations".to_owned(),)]);
    assert!(migrate(&db, &domains, false).await.unwrap().is_empty());
}

/// `--fake-initial`: a domain whose tables are there (made by another
/// program) has its first migration recorded, the others run; a domain
/// whose tables are there in part is refused.
#[tokio::test]
async fn fake_initial_records_a_first_migration_whose_tables_are_there() {
    let Some(db) = fresh("migrations_fake_initial").await else {
        return;
    };
    let domains = domains("fake_initial");
    make(&domains, &mut NoRename, None).unwrap();
    let fleet = domains.iter().find(|d| d.name == "fleet").unwrap();
    let first = std::fs::read_to_string(fleet.dir.join("0001_initial.sql")).unwrap();
    // The fleet's tables, made by another program.
    // The fleet points to the network: its tables first, by their migrations.
    zeste::migrations::migrate_only(&db, &domains, Some(&["network", "accounts"][..]), false)
        .await
        .unwrap();
    db.batch_execute(&first).await.unwrap();
    let done = migrate_fake_initial(&db, &domains, None).await.unwrap();
    assert!(done.contains(&("fleet".to_owned(), "0001_initial".to_owned())));
    assert!(done.iter().any(|(d, _)| d == "booking"));
    assert!(
        status(&db, &domains)
            .await
            .unwrap()
            .iter()
            .all(|s| s.applied)
    );

    // Some tables only: neither a database to take over nor an empty one.
    let Some(db) = fresh("migrations_fake_partial").await else {
        return;
    };
    zeste::migrations::migrate_only(&db, &domains, Some(&["network", "accounts"][..]), false)
        .await
        .unwrap();
    db.batch_execute("CREATE TABLE fleet_train (id bigint PRIMARY KEY)")
        .await
        .unwrap();
    let refused = migrate_fake_initial(&db, &domains, Some(&["fleet"][..]))
        .await
        .unwrap_err()
        .to_string();
    assert!(refused.contains("fleet 0001_initial creates"), "{refused}");
    assert!(
        refused.contains("the database has 1 of them (fleet_train)"),
        "{refused}"
    );
}

#[tokio::test]
async fn the_models_change_and_the_database_follows() {
    let Some(db) = fresh("migrations_changes").await else {
        return;
    };
    let mut domains = domains("changes");
    make(&domains, &mut NoRename, None).unwrap();
    migrate(&db, &domains, false).await.unwrap();
    db.batch_execute(
        "INSERT INTO network_region (id, name) VALUES (1, 'France');
         INSERT INTO network_station (id, code, name, city, region_id)
         VALUES (1, 'ALP', 'Alpha', 'Alphaville', 1)",
    )
    .await
    .unwrap();

    // The stations' `code` becomes `reference`, and they get two columns:
    // one that can be empty, one that cannot.
    let network = domains.iter_mut().find(|d| d.name == "network").unwrap();
    let station = network
        .tables
        .iter_mut()
        .find(|t| t.name == "network_station")
        .unwrap();
    *station = changed(station, |columns| {
        for column in columns.iter_mut().filter(|c| c.name == "code") {
            column.name = "reference";
        }
        columns.push(ColumnDef {
            nullable: true,
            ..ColumnDef::new("note", "text")
        });
        columns.push(ColumnDef {
            nullable: false,
            ..ColumnDef::new("rank", "integer")
        });
    });
    let mut renames = Renames(vec!["network_station.code=reference".to_owned()]);
    let written = make(&domains, &mut renames, Some("station reference")).unwrap();
    assert_eq!(written.len(), 1);
    assert_eq!(written[0].name, "0003_station_reference");
    assert_eq!(
        written[0].operations,
        [
            "rename network_station.code to reference",
            "add network_station.note",
            "add network_station.rank",
            // The uniqueness of the column follows its name.
            "rename network_station_code_key to network_station_reference_key",
        ]
    );
    // The new required column has no value for the row that exists: the
    // migration says so, and is refused until someone writes it.
    assert!(written[0].to_complete);
    let refused = migrate(&db, &domains, false).await.unwrap_err().to_string();
    assert!(refused.contains("has a step to complete"), "{refused}");
    let path = &written[0].path;
    let text = std::fs::read_to_string(path).unwrap();
    let start = text.find(TO_COMPLETE).unwrap();
    let end = text[start..].find("ALTER TABLE").unwrap() + start;
    let completed = format!(
        "{}UPDATE network_station SET rank = 1;\n{}",
        &text[..start],
        &text[end..]
    );
    std::fs::write(path, completed).unwrap();

    let applied = migrate(&db, &domains, false).await.unwrap();
    assert_eq!(applied.len(), 1);
    // Renamed, not dropped: the value is still there.
    let rows: Vec<(String, i32, Option<String>)> = db
        .query_sql(
            "SELECT reference::text, rank, note FROM network_station",
            &[],
        )
        .await
        .unwrap();
    assert_eq!(rows, vec![("ALP".to_owned(), 1, None)]);

    // A migration that fails leaves nothing of itself.
    let users = domains.iter_mut().find(|d| d.name == "accounts").unwrap();
    let user = users
        .tables
        .iter_mut()
        .find(|t| t.name == "accounts_user")
        .unwrap();
    *user = changed(user, |columns| {
        columns.push(ColumnDef {
            nullable: true,
            ..ColumnDef::new("phone", "text")
        });
    });
    let written = make(&domains, &mut NoRename, None).unwrap();
    let path = &written[0].path;
    let broken = std::fs::read_to_string(path).unwrap() + "\nSELECT no_such_function();\n";
    std::fs::write(path, broken).unwrap();
    assert!(migrate(&db, &domains, false).await.is_err());
    let columns: Vec<(i64,)> = db
        .query_sql(
            "SELECT count(*) FROM information_schema.columns \
             WHERE table_schema = current_schema() AND table_name = 'accounts_user' \
             AND column_name = 'phone'",
            &[],
        )
        .await
        .unwrap();
    assert_eq!(columns, vec![(0,)]);
    let pending: Vec<String> = status(&db, &domains)
        .await
        .unwrap()
        .into_iter()
        .filter(|s| !s.applied)
        .map(|s| s.name)
        .collect();
    assert_eq!(pending, ["0003_add_accounts_user_phone"]);

    // An applied migration edited afterwards is noticed.
    let first = domains[0].dir.join("0001_initial.sql");
    let edited = std::fs::read_to_string(&first).unwrap() + "\n-- edited\n";
    std::fs::write(&first, edited).unwrap();
    let changed: Vec<bool> = status(&db, &domains)
        .await
        .unwrap()
        .into_iter()
        .filter(|s| s.domain == domains[0].name && s.name == "0001_initial")
        .map(|s| s.changed)
        .collect();
    assert_eq!(changed, [true]);
}

#[tokio::test]
async fn several_processes_migrate_at_once() {
    let Some(db) = fresh("migrations_together").await else {
        return;
    };
    let domains = domains("together");
    let written = make(&domains, &mut NoRename, None).unwrap();
    // The instances of a deployment starting together: each migration is
    // applied by one of them, the others wait and find it done.
    let (a, b, c) = tokio::join!(
        migrate(&db, &domains, false),
        migrate(&db, &domains, false),
        migrate(&db, &domains, false),
    );
    let applied = a.unwrap().len() + b.unwrap().len() + c.unwrap().len();
    assert_eq!(applied, written.len());
    assert_eq!(
        db.check_schema(&sample::app().schema()).await.unwrap(),
        vec![]
    );
}

#[tokio::test]
async fn names_indexes_and_conditions_follow_the_models() {
    use zeste::schema::{CheckDef, IndexDef, Reference};
    let Some(db) = fresh("migrations_names").await else {
        return;
    };
    let mut domains = domains("names");
    make(&domains, &mut NoRename, None).unwrap();
    migrate(&db, &domains, false).await.unwrap();

    // The relations take the names another application gave their key,
    // lose an index, and get one written by hand and a condition.
    for table in domains.iter_mut().flat_map(|d| d.tables.iter_mut()) {
        if table.name == "fleet_wagon" {
            *table = changed(table, |columns| {
                for column in columns.iter_mut().filter(|c| c.name == "train_id") {
                    column.references = Some(Reference {
                        name: Some("fleet_wagon_train_id_1a2b_fk_fleet_train_id"),
                        index: Some("fleet_wagon_train_id_1a2b"),
                        ..column.references.unwrap()
                    });
                }
            });
            table.indexes = &[IndexDef {
                name: Some("fleet_wagon_seated"),
                columns: &[],
                unique: false,
                sql: Some("(train_id, position) WHERE kind <> 'freight'"),
                condition: None,
                vector: None,
            }];
            table.checks = &[CheckDef {
                name: "fleet_wagon_position_check",
                sql: "position > 0",
            }];
        }
        if table.name == "network_station" {
            // Only the index on `status` stays, under a new name.
            table.indexes = &[IndexDef {
                name: Some("network_station_by_status"),
                columns: &["status"],
                unique: false,
                sql: None,
                condition: None,
                vector: None,
            }];
        }
    }
    let written = make(&domains, &mut NoRename, None).unwrap();
    let operations: Vec<String> = written
        .iter()
        .flat_map(|w| {
            w.operations
                .iter()
                .map(move |op| format!("{}: {op}", w.domain))
        })
        .collect();
    assert_eq!(operations, EXPECTED_OPERATIONS);
    migrate(&db, &domains, false).await.unwrap();
    // The database has them all, under those names.
    let tables: Vec<Table> = domains.iter().flat_map(|d| d.tables.clone()).collect();
    assert_eq!(db.check_constraints(&tables).await.unwrap(), vec![]);

    // A database that names them otherwise says which, and how to follow.
    db.batch_execute("ALTER INDEX fleet_wagon_train_id_1a2b RENAME TO elsewhere")
        .await
        .unwrap();
    let differences = db.check_constraints(&tables).await.unwrap();
    assert_eq!(
        differences
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        [
            "fleet_wagon: the index on (train_id) is `elsewhere` in the database, \
          `fleet_wagon_train_id_1a2b` in the models"
        ]
    );
    assert_eq!(
        differences[0].rename().unwrap(),
        "ALTER INDEX \"elsewhere\" RENAME TO \"fleet_wagon_train_id_1a2b\";"
    );
    // What the models do not declare is said too.
    db.batch_execute(
        "ALTER INDEX elsewhere RENAME TO fleet_wagon_train_id_1a2b; \
         CREATE INDEX extra ON network_station (code)",
    )
    .await
    .unwrap();
    let differences = db.check_constraints(&tables).await.unwrap();
    assert_eq!(differences.len(), 1);
    assert!(
        differences[0].to_string().starts_with(
            "network_station: `extra`: in the database, not in the models (CREATE INDEX extra"
        ),
        "{}",
        differences[0]
    );
}

/// What `names_indexes_and_conditions_follow_the_models` changes, as the
/// migrations of its two domains say it.
const EXPECTED_OPERATIONS: [&str; 9] = [
    "network: drop index network_station_region_id_status_idx",
    "network: drop index network_station_name_lower_idx",
    "network: drop index network_station_position_idx",
    "network: rename network_station_status_idx to network_station_by_status",
    "fleet: rename fleet_wagon_train_id_fkey to fleet_wagon_train_id_1a2b_fk_fleet_train_id",
    "fleet: rename fleet_wagon_train_id_idx to fleet_wagon_train_id_1a2b",
    "fleet: drop fleet_wagon fleet_wagon_capacity_check",
    "fleet: index fleet_wagon fleet_wagon_seated",
    "fleet: check fleet_wagon fleet_wagon_position_check",
];

/// `migrate --only a,b`: the domains named, the others left; an unknown
/// name refused.
#[test]
fn some_domains_only() {
    let domains = domains("only");
    let chosen = zeste::migrations::only_domains(&domains, &["fleet", "network"]).unwrap();
    let names: Vec<&str> = chosen.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, ["network", "fleet"], "in the application's order");
    assert!(zeste::migrations::only_domains(&domains, &["nowhere"]).is_err());
}

/// `migrate --only a`: a domain whose migrations depend on another's is
/// applied once that other is; before, refused. The other domains are
/// never applied by it.
#[tokio::test]
async fn some_domains_only_after_what_they_depend_on() {
    let Some(db) = fresh("migrations_only").await else {
        return;
    };
    let domains = domains("only_applied");
    make(&domains, &mut NoRename, None).unwrap();
    // A migration that depends on another domain's.
    let ordered = zeste::migrations::ordered(&domains).unwrap();
    let (later, earlier) = ordered
        .iter()
        .find_map(|m| {
            m.depends
                .iter()
                .find(|d| d.0 != m.domain)
                .map(|d| (m.domain.clone(), d.0.clone()))
        })
        .expect("a domain that depends on another");
    let later_only = [later.as_str()];
    let err = zeste::migrations::migrate_only(&db, &domains, Some(&later_only), false)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("is not applied"), "{err}");
    // The other domains applied, then this one: only this one.
    let others: Vec<&str> = domains
        .iter()
        .map(|d| d.name.as_str())
        .filter(|n| *n != later)
        .collect();
    assert!(others.contains(&earlier.as_str()));
    zeste::migrations::migrate_only(&db, &domains, Some(&others), false)
        .await
        .unwrap();
    let applied = zeste::migrations::migrate_only(&db, &domains, Some(&later_only), false)
        .await
        .unwrap();
    assert!(!applied.is_empty());
    assert!(
        applied.iter().all(|(domain, _)| *domain == later),
        "{applied:?}"
    );
}
