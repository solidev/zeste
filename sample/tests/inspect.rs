//! A database read back as a state: the schema the sample's migrations
//! build, inspected, is what its models describe, every name included.

mod common;

use zeste::db::inspect::differences;
use zeste::migrations::State;

#[tokio::test]
async fn the_migrated_schema_is_what_the_models_describe() {
    let Some(db) = common::fresh("inspect_sample").await else {
        return;
    };
    let app = sample::app();
    zeste::migrations::extensions_in_public(&db, app.migrations())
        .await
        .expect("extensions");
    zeste::migrations::migrate(&db, app.migrations(), false)
        .await
        .expect("migrations");
    db.batch_execute("COMMENT ON COLUMN network_station.city IS 'The city.'")
        .await
        .unwrap();
    let inspected = db.inspect("inspect_sample").await.expect("inspect");
    assert!(inspected.problems.is_empty(), "{:?}", inspected.problems);
    // The columns' comments are read.
    assert_eq!(
        inspected
            .comments
            .get(&("network_station".to_owned(), "city".to_owned()))
            .map(String::as_str),
        Some("The city.")
    );

    let mut models = State::default();
    for domain in app.migrations() {
        models.tables.extend(State::of_domain(domain).tables);
    }
    // The plugins' tables are theirs: an inspection leaves them out.
    models.tables.retain(|t| !t.name.starts_with("zeste_"));
    // A column a later migration adds is the table's last, wherever the
    // model declares it (a line's logo, before its field groups' columns):
    // the columns are compared whatever their order.
    let mut database = inspected.state.clone();
    for state in [&mut models, &mut database] {
        for table in &mut state.tables {
            table.columns.sort_by(|a, b| a.name.cmp(&b.name));
        }
    }
    let found = differences(&models, &database, false);
    assert!(found.is_empty(), "{found:#?}");

    // Read twice, the same: the reading is stable.
    let again = db.inspect("inspect_sample").await.expect("inspect");
    assert!(differences(&inspected.state, &again.state, true).is_empty());
}
