//! The application's tests: its checks, its migrations on a database, its
//! API.

use serde_json::json;

// ANCHOR: tests
#[test]
fn the_application_holds_together() {
    zeste::testing::check(&hello::app());
}

#[test]
fn the_migrations_build_what_the_models_describe() {
    zeste::testing::check_database(&hello::app());
}

#[zeste::test(app = hello::app())]
async fn a_station_is_added_then_listed(t: zeste::testing::Test) {
    let brest = json!({ "name": "Brest", "city": "Brest" });
    t.client()
        .post("/stations")
        .json(&brest)
        .await
        .assert_status(201);
    let listed = t.client().get("/stations").await.assert_status(200).json();
    assert_eq!(listed["results"][0]["name"], "Brest");
}
// ANCHOR_END: tests
