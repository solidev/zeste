//! Fixtures (`zeste_db::fixtures`, `dumpdata`, `loaddata`): the railway's
//! rows dumped, loaded into an empty database the same, loaded again
//! (updated, not doubled); a fixture as Django writes one (`app.model`, a
//! key's field named without `_id`, a many-to-many list); the identities
//! set past the keys loaded.

mod common;

use serde_json::{Value, json};
use zeste::db::fixtures::{dump, load};
use zeste::testing::Test;

#[zeste::test(schema, seed = "../seed.sql")]
async fn the_railway_dumped_and_loaded_again(t: Test) {
    let tables = sample::app().schema();
    let dumped = dump(&t.db, &tables).await.unwrap();
    assert!(dumped.iter().any(|o| o["model"] == "network_station"));
    let station = dumped
        .iter()
        .find(|o| o["model"] == "network_station" && o["pk"] == 1)
        .unwrap();
    assert_eq!(station["fields"]["region_id"], 1);

    // An empty database, made by the migrations: the same rows.
    let Some(empty) = common::fresh("fixtures_empty").await else {
        return;
    };
    zeste::migrations::migrate(&empty, sample::app().migrations(), false)
        .await
        .unwrap();
    let loaded = load(&empty, &tables, &dumped).await.unwrap();
    assert!(
        loaded
            .tables
            .iter()
            .any(|(t, n)| *t == "network_station" && *n > 0)
    );
    assert_eq!(dump(&empty, &tables).await.unwrap(), dumped);
    // Loaded again: updated, not doubled.
    load(&empty, &tables, &dumped).await.unwrap();
    assert_eq!(dump(&empty, &tables).await.unwrap(), dumped);
    // The next region the application makes gets a key of its own.
    let (next,): (i64,) = empty
        .query_sql(
            "INSERT INTO network_region (name) VALUES ('Corse') RETURNING id",
            &[],
        )
        .await
        .unwrap()
        .remove(0);
    let (regions,): (i64,) = empty
        .query_sql(
            "SELECT max(id) FROM network_region WHERE name <> 'Corse'",
            &[],
        )
        .await
        .unwrap()
        .remove(0);
    assert!(next > regions, "{next} after {regions}");
}

#[zeste::test(seed = "../seed.sql")]
async fn a_fixture_as_django_writes_it(t: Test) {
    let tables = sample::app().schema();
    let fixture: Vec<Value> = vec![
        json!({ "model": "network.region", "pk": 41, "fields": { "name": "Ajaccio", "parent": 40 } }),
        json!({ "model": "network.region", "pk": 40, "fields": { "name": "Corse", "parent": null } }),
        json!({ "model": "network.station", "pk": 40, "fields": {
            "name": "Ajaccio", "code": "AJA", "city": "Ajaccio", "platforms": 3, "region": 41,
            "status": "open"
        } }),
    ];
    load(&t.db, &tables, &fixture).await.unwrap();
    let (name, region): (String, i64) =
        t.db.query_sql(
            "SELECT name, region_id FROM network_station WHERE id = 40",
            &[],
        )
        .await
        .unwrap()
        .remove(0);
    assert_eq!((name.as_str(), region), ("Ajaccio", 41));
    // A region whose parent comes after it in the file: set once both are in.
    let (parent,): (Option<i64>,) =
        t.db.query_sql("SELECT parent_id FROM network_region WHERE id = 41", &[])
            .await
            .unwrap()
            .remove(0);
    assert_eq!(parent, Some(40));
    // A model no table is: refused, nothing written.
    let wrong = vec![json!({ "model": "nowhere.thing", "pk": 1, "fields": {} })];
    let refused = load(&t.db, &tables, &wrong).await.unwrap_err().to_string();
    assert!(refused.contains("`nowhere.thing` is no table"), "{refused}");
}

/// Rows written several at once: more than a statement takes, rows that
/// give other columns between them, a key given twice (the last one wins).
#[zeste::test(seed = "../seed.sql")]
async fn many_rows_of_several_shapes(t: Test) {
    let tables = sample::app().schema();
    let region =
        |id: i64, fields: Value| json!({ "model": "network.region", "pk": id, "fields": fields });
    let mut fixture: Vec<Value> = (0..2_500_i64)
        .map(|i| match i % 500 {
            // No parent said: another list of columns.
            0 => region(10_000 + i, json!({ "name": format!("R{i}") })),
            // The parent comes after its child.
            _ => region(
                10_000 + i,
                json!({ "name": format!("R{i}"), "parent": 10_000 + i - i % 500 + 499 * i64::from(i % 500 != 499) }),
            ),
        })
        .collect();
    fixture.push(region(12_499, json!({ "name": "Twice", "parent": null })));
    let loaded = load(&t.db, &tables, &fixture).await.unwrap();
    assert_eq!(loaded.tables, [("network_region", 2_501)]);
    let (rows, children, last): (i64, i64, String) =
        t.db.query_sql(
            "SELECT count(*), count(parent_id), max(name) FILTER (WHERE id = 12499) \
             FROM network_region WHERE id >= 10000",
            &[],
        )
        .await
        .unwrap()
        .remove(0);
    // Five regions say no parent; the one given twice loses its own.
    assert_eq!((rows, children, last.as_str()), (2_500, 2_494, "Twice"));
}

/// The lists of many-to-many keys replace the links the rows had, and
/// leave the other rows' alone; a key given twice is one link.
#[zeste::test(seed = "../seed.sql")]
async fn the_links_are_replaced(t: Test) {
    let tables = sample::app().schema();
    let links = async || -> Vec<(i64, i64)> {
        t.db.query_sql(
            "SELECT user_id, group_id FROM accounts_user_groups ORDER BY 1, 2",
            &[],
        )
        .await
        .unwrap()
    };
    // The seed's: alice (3) ships; bob (4) drives and ships.
    assert_eq!(links().await, [(3, 2), (4, 1), (4, 2)]);
    let dumped = dump(&t.db, &tables).await.unwrap();
    let user = |id: i64, groups: Value| {
        let mut user = dumped
            .iter()
            .find(|o| o["model"] == "accounts_user" && o["pk"] == id)
            .unwrap()
            .clone();
        user["fields"]["groups"] = groups;
        user
    };
    let given = [user(5, json!([2, 1, 2])), user(3, json!([]))];
    load(&t.db, &tables, &given).await.unwrap();
    assert_eq!(links().await, [(4, 1), (4, 2), (5, 1), (5, 2)]);
    // A user given twice has the groups it is given last.
    let given = [user(5, json!([2])), user(5, json!([1]))];
    load(&t.db, &tables, &given).await.unwrap();
    assert_eq!(links().await, [(4, 1), (4, 2), (5, 1)]);
    // A group that is not there: refused, the links as they were.
    let wrong = [user(4, json!([99]))];
    assert!(load(&t.db, &tables, &wrong).await.is_err());
    assert_eq!(links().await, [(4, 1), (4, 2), (5, 1)]);
}
