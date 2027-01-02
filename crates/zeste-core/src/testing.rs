//! What an application's tests need: the checks of `check`, the same on a
//! database, and (feature `testing`) `#[zeste::test]`, a client and the
//! test's tools.
//!
//! ```ignore
//! # // from: examples/hello/tests/api.rs#tests
//! #[test]
//! fn the_application_holds_together() {
//!     zeste::testing::check(&hello::app());
//! }
//!
//! #[test]
//! fn the_migrations_build_what_the_models_describe() {
//!     zeste::testing::check_database(&hello::app());
//! }
//!
//! #[zeste::test(app = hello::app())]
//! async fn a_station_is_added_then_listed(t: zeste::testing::Test) {
//!     let brest = json!({ "name": "Brest", "city": "Brest" });
//!     t.client()
//!         .post("/stations")
//!         .json(&brest)
//!         .await
//!         .assert_status(201);
//!     let listed = t.client().get("/stations").await.assert_status(200).json();
//!     assert_eq!(listed["results"][0]["name"], "Brest");
//! }
//! ```
//!
//! A `#[zeste::test]` runs in a transaction rolled back at its end, on a
//! schema its test binary migrates once (Django's `TestCase`);
//! `#[zeste::test(schema)]` gives it a schema of its own (Django's
//! `TransactionTestCase`). Its [`Test`] has the database, the application,
//! a [`Client`] (DRF's `APIClient`: requests served in process, each
//! answer held to the OpenAPI document), users, the mail sent, the jobs,
//! the statements counted.
//!
//! The tests on PostgreSQL run on `ZESTE_TEST_DATABASE_URL`, read from the
//! environment or from the project's `.env`. Without it they **fail**,
//! and say what to do: a test that cannot run does not pass. To skip them
//! on purpose, `ZESTE_TEST_SKIP_DATABASE=1`: they then pass without
//! running (see [`zeste_db::testing`]).

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "what a test calls: a panic is how a test fails"
)]

#[cfg(feature = "testing")]
mod client;
#[cfg(feature = "testing")]
mod openapi;
#[cfg(feature = "testing")]
mod test;

#[cfg(feature = "testing")]
pub use client::{
    ActionCall, ActionName, Client, Multipart, Page, RequestBuilder, Response, Typed, TypedList,
};
#[cfg(all(feature = "testing", feature = "nested-routes"))]
pub use client::{NestedCalls, ParentKeys};
/// The plugins' traits on a test, which `#[zeste::test]` brings into its
/// body (`t.mail()`, `t.jobs()`): none in zeste's core; the facade `zeste`
/// names those of the plugin crates it re-exports.
#[doc(hidden)]
pub mod __plugins {}

#[cfg(feature = "testing")]
pub use test::{__pinned, __run, __schema, CommandBuilder, Queries, Test, User, UserBuilder};

use zeste_api::Application;
use zeste_db::Db;
use zeste_db::migrations::{
    NoRename, clashes, misplaced, pending_changes, stale_indexes, unmigrated,
};

pub use zeste_db::testing::{DATABASE_URL, SKIP_DATABASE};

/// What `check` reports, as a list: the models that do not hold together
/// across domains, the changes without a migration, the folders whose index
/// is not what they have, the paths served twice.
pub fn problems(app: &Application) -> Vec<String> {
    let domains = app.migrations();
    let mut problems: Vec<String> =
        zeste_query::lint::lint(&app.schema(), app.declared_relations())
            .iter()
            .map(ToString::to_string)
            .collect();
    problems.extend(clashes(domains));
    problems.extend(misplaced(domains));
    problems.extend(app.missing_extensions());
    problems.extend(app.option_problems());
    problems.extend(app.route_problems());
    problems.extend(app.plugin_problems());
    problems.extend(app.throttle_problems());
    problems.extend(app.document_problems());
    problems.extend(app.file_problems());
    problems.extend(app.pagination_problems().0);
    match pending_changes(domains, &mut NoRename) {
        Ok(changes) => problems.extend(changes.into_iter().flat_map(|(domain, operations)| {
            operations
                .into_iter()
                .map(move |operation| format!("{domain}: {} (no migration)", operation.summary()))
        })),
        Err(error) => problems.push(error.to_string()),
    }
    match stale_indexes(domains) {
        Ok(stale) => problems.extend(
            stale
                .into_iter()
                .map(|domain| format!("{domain}: the index of the migrations is stale")),
        ),
        Err(error) => problems.push(error.to_string()),
    }
    match unmigrated(domains) {
        Ok(behind) => {
            problems.extend(behind.into_iter().map(|domain| {
                format!("{domain}: the migrations compiled in are behind the models")
            }))
        }
        Err(error) => problems.push(error.to_string()),
    }
    problems.dedup();
    problems
}

/// Fails the test if `check` would: run `make` to fix what is reported.
#[track_caller]
pub fn check(app: &Application) {
    let problems = problems(app);
    assert!(
        problems.is_empty(),
        "the application does not hold together (`make` writes the missing migrations):\n- {}",
        problems.join("\n- ")
    );
}

/// What `check` cannot see without a database: the application's
/// migrations, applied to an empty schema, build the tables, columns,
/// constraints and indexes its models describe. Fails the test
/// otherwise, with the differences.
///
/// On [`DATABASE_URL`], in a schema of its own (`zeste_check_database`);
/// without a database the test fails, unless skipped on purpose (see the
/// [module](self)).
#[cfg(feature = "cli")]
#[track_caller]
pub fn check_database(app: &Application) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime for the check");
    let differences = runtime.block_on(async {
        let db = fresh_schema(app, "zeste_check_database").await?;
        let tables = app.schema();
        let mut differences = db.check_schema(&tables).await.expect("the schema, read");
        differences.extend(
            db.check_constraints(&tables)
                .await
                .expect("the constraints, read"),
        );
        Some(differences)
    });
    if let Some(differences) = differences {
        assert!(
            differences.is_empty(),
            "the migrations do not build what the models describe:\n- {}",
            differences
                .iter()
                .map(|d| format!("{d:?}"))
                .collect::<Vec<_>>()
                .join("\n- ")
        );
    }
}

/// An empty schema of its own, named `schema`, dropped first if it was
/// there. `None` when the tests on PostgreSQL are skipped on purpose
/// ([`SKIP_DATABASE`]): the test returns.
///
/// # Panics
///
/// Without [`DATABASE_URL`], unless skipped on purpose: a test that
/// cannot run fails.
pub async fn empty_schema(schema: &str) -> Option<Db> {
    let url = zeste_db::testing::database_url()?;
    Some(
        Db::connect_fresh_schema(&url, schema)
            .await
            .expect("test schema"),
    )
}

/// The same, migrated: the application's migrations, as they are compiled
/// into it, applied.
pub async fn fresh_schema(app: &Application, schema: &str) -> Option<Db> {
    let db = empty_schema(schema).await?;
    zeste_db::migrations::extensions_in_public(&db, app.migrations())
        .await
        .expect("extensions");
    zeste_db::migrations::migrate(&db, app.migrations(), false)
        .await
        .expect("migrations");
    Some(db)
}
