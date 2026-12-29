//! What `zeste check` checks, run with the tests, and what it cannot see
//! without a database.

/// The models hold together across domains, and every change of them has
/// its migration.
#[test]
fn the_application_holds_together() {
    zeste::testing::check(&app::app());
}

/// The migrations, applied to an empty schema, build what the models
/// describe. On `ZESTE_TEST_DATABASE_URL` (`.env` has it): without a
/// database this test fails; `ZESTE_TEST_SKIP_DATABASE=1` skips it.
#[test]
fn the_migrations_build_what_the_models_describe() {
    zeste::testing::check_database(&app::app());
}

/// The API, served in process by the tests' client, in a transaction
/// rolled back at the end: what a test of a resource starts from
/// (`t.user("alice").await`, `t.client().as_user(&alice).get("/trains")`).
#[zeste::test]
async fn the_api_answers(t: zeste::testing::Test) {
    // A path no resource serves.
    t.client().get("/nothing").await.assert_status(404);
}
