//! The models, their migrations and the database: each must follow from
//! the others. (See `common/mod.rs` for the environment variable.)

mod common;

use zeste::testing::Test;

use sample::network::Station;
use zeste::migrations::status;
use zeste::prelude::*;

/// What `check` checks, run with the tests: every key and every relation
/// written with the name of a table or of a column names something that is
/// there (the models are in a crate per domain, and no crate sees both
/// sides of a relation between two of them), and a change of the models
/// without its migration fails here.
#[test]
fn the_application_holds_together() {
    zeste::testing::check(&sample::app());
}

/// The same on a database, as the test `zeste new` writes: the migrations,
/// applied to an empty schema, build what the models describe.
#[test]
fn the_migrations_build_what_the_models_describe_by_zeste() {
    zeste::testing::check_database(&sample::app());
}

/// The migrations compiled into the application build the database the
/// models describe: tables, columns, constraints and indexes.
#[zeste::test(seed = "../seed.sql")]
async fn the_migrations_build_what_the_models_describe(t: Test) {
    let db = t.db.clone();
    let tables = sample::app().schema();
    assert_eq!(db.check_schema(&tables).await.unwrap(), vec![]);
    assert_eq!(db.check_constraints(&tables).await.unwrap(), vec![]);
    // The network and the accounts point to each other: each creates its
    // tables first and adds its key to the other in a second migration.
    let applied: Vec<String> = status(&db, sample::app().migrations())
        .await
        .unwrap()
        .into_iter()
        .map(|s| {
            assert!(s.applied && !s.changed);
            format!("{} {}", s.domain, s.name)
        })
        .collect();
    assert_eq!(
        applied,
        [
            "network 0001_initial",
            "accounts 0001_initial",
            "network 0002_keys",
            "network 0003_station_photo",
            "network 0004_lines",
            "network 0005_line_images",
            "network 0006_geography",
            "network 0007_extension_unaccent",
            "network 0008_keys_of_other_types",
            "network 0009_time_and_interval",
            "network 0010_folded",
            "network 0011_station_facilities",
            "network 0012_trigram",
            "accounts 0002_keys",
            "accounts 0003_user_email",
            "accounts 0004_sign_in",
            "network 0013_line_grants",
            "network 0014_vector",
            "network 0015_region_grants",
            "network 0016_spatial_indexes",
            "network 0017_region_stats",
            "accounts 0005_user_confirmed",
            "fleet 0001_initial",
            "fleet 0002_extension_unaccent",
            "fleet 0003_driver_grade",
            "timetable 0001_initial",
            "timetable 0002_time_and_interval",
            "timetable 0003_one_departure",
            "booking 0001_initial",
            // The plugins' tables, in the order the plugins are given:
            // applied with the application's.
            "zeste_audit 0001_initial",
            "zeste_mail 0001_initial",
            "zeste_redirect 0001_initial",
            "zeste_auth 0001_initial",
            "zeste_auth 0002_blacklist",
            "zeste_auth 0003_email",
            "zeste_auth 0004_api_tokens",
            "zeste_auth 0005_token_scopes",
            "zeste_jobs 0001_initial",
            "zeste_jobs 0002_dedupe_limit",
            "zeste_jobs 0003_cancel",
        ]
    );
    // What the models declare is enforced by the database.
    let refused = db
        .batch_execute("UPDATE network_station SET platforms = -1 WHERE id = 1")
        .await
        .unwrap_err();
    assert!(
        refused
            .to_string()
            .contains("network_station_platforms_check"),
        "{refused}"
    );
}

/// The schema written from the models alone, without the migrations, is
/// the same database: the seed data loads in it.
#[tokio::test]
async fn the_schema_written_from_the_models_is_a_working_database() {
    let Some(db) = common::fresh("schema_generated").await else {
        return;
    };
    let tables = sample::app().schema();
    db.batch_execute(&zeste::schema::ddl(&tables))
        .await
        .unwrap();
    assert_eq!(db.check_schema(&tables).await.unwrap(), vec![]);
    assert_eq!(db.check_constraints(&tables).await.unwrap(), vec![]);
    db.batch_execute(include_str!("../seed.sql")).await.unwrap();
    assert_eq!(db.count(&Query::<Station>::new()).await.unwrap(), 6);
}

/// A database that is not what the models say is told apart, difference by
/// difference.
#[zeste::test(seed = "../seed.sql")]
async fn drift_is_reported(t: Test) {
    let db = t.db.clone();
    db.batch_execute(
        "ALTER TABLE network_station DROP COLUMN opened;
         ALTER TABLE network_station ALTER COLUMN city TYPE text;
         ALTER TABLE network_station ADD COLUMN altitude integer NOT NULL DEFAULT 0;
         ALTER TABLE fleet_driver ALTER COLUMN name DROP NOT NULL;
         DROP TABLE timetable_stop;",
    )
    .await
    .unwrap();
    let report: Vec<String> = db
        .check_schema(&sample::app().schema())
        .await
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        report,
        [
            "network_station.city: the model says character varying(100), the database text",
            "network_station.opened: in the model, not in the database",
            "network_station.altitude: in the database, not in the model (NOT NULL)",
            "fleet_driver.name: not nullable in the model, nullable in the database",
            "timetable_stop: the table does not exist",
        ]
    );
    // And the statements that would bring it back, as a draft to review.
    let changes = db.plan_migration(&sample::app().schema()).await.unwrap();
    let draft = zeste::schema::migration(&changes);
    assert!(draft.contains("CREATE TABLE \"timetable_stop\""), "{draft}");
    assert!(draft.contains("-- DESTRUCTIVE"), "{draft}");
}
