//! Test database: a fresh schema per test, built by the application's own
//! migrations (those compiled into it) and filled with `seed.sql`.
//!
//! The tests on PostgreSQL run on `ZESTE_TEST_DATABASE_URL`
//! (`docker compose up -d` gives one at
//! `postgres://zeste:zeste@127.0.0.1:54329/zeste_sample`); without it they
//! fail, unless skipped on purpose with `ZESTE_TEST_SKIP_DATABASE=1`.
#![allow(dead_code)]

use zeste::prelude::Db;

/// A fresh, empty schema, with `unaccent` (the search uses it). `None` when
/// the tests on PostgreSQL are skipped on purpose.
pub async fn fresh(schema: &str) -> Option<Db> {
    let db = zeste::testing::empty_schema(schema).await?;
    // `unaccent` is installed once per database, in `public`. The lock
    // keeps parallel tests, and the migrations (it is theirs), from
    // creating it at the same time; it is held until the statement's
    // transaction ends: released before, the next one would not see the
    // extension yet, and fail on its name.
    db.batch_execute(
        "SELECT pg_advisory_xact_lock(7226392130127071);
         CREATE EXTENSION IF NOT EXISTS unaccent WITH SCHEMA public;",
    )
    .await
    .expect("unaccent extension");
    Some(db)
}

/// A schema migrated and seeded.
pub async fn seeded(schema: &str) -> Option<Db> {
    let db = fresh(schema).await?;
    zeste::migrations::extensions_in_public(&db, sample::app().migrations())
        .await
        .expect("extensions");
    zeste::migrations::migrate(&db, sample::app().migrations(), false)
        .await
        .expect("migrations");
    db.batch_execute(include_str!("../../seed.sql"))
        .await
        .expect("seed data");
    Some(db)
}
