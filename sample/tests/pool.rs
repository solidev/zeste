//! The limits of time on the way to the database: a
//! pool whose connections are all in use, and a statement that does not
//! end. In a file of its own: it sets the pool's variables, which every
//! pool of the process reads.

use zeste::api::ApiError;
use zeste::prelude::*;

#[tokio::test]
async fn a_busy_pool_and_an_endless_statement() {
    let Some(url) = zeste::db::testing::database_url() else {
        return;
    };
    // One connection, and a short wait for it.
    // SAFETY: the only test of this file, before any other thread reads
    // the environment.
    unsafe {
        std::env::set_var("ZESTE_DB_POOL_SIZE", "1");
        std::env::set_var("ZESTE_DB_POOL_WAIT_MS", "300");
    }
    assert_eq!(zeste::db::settings::problems(), Vec::<String>::new());
    let db = Db::connect(&url).unwrap();
    assert_eq!(db.pool_status().unwrap().max_size, 1);

    // The one connection is held by a statement that takes two seconds.
    let busy = {
        let db = db.clone();
        tokio::spawn(async move { db.batch_execute("SELECT pg_sleep(2)").await })
    };
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let started = std::time::Instant::now();
    let refused = db.batch_execute("SELECT 1").await.unwrap_err();
    // Refused after the wait, not after the two seconds.
    assert!(started.elapsed() < std::time::Duration::from_millis(1500));
    assert!(matches!(refused, zeste::db::Error::Pool(_)), "{refused}");
    let said = refused.to_string();
    assert!(said.contains("no connection was free in time"), "{said}");
    assert!(said.contains("the 1 connections of the pool"), "{said}");
    // What a client is answered: the server is busy, it may try again.
    let answer = ApiError::from(refused);
    assert_eq!(answer.status(), 503);
    assert_eq!(
        answer.body(),
        serde_json::json!({ "detail": "Service unavailable." })
    );
    busy.await.unwrap().unwrap();
    // The connection is free again.
    db.batch_execute("SELECT 1").await.unwrap();

    // A statement that does not end is ended by PostgreSQL, when the
    // address says so: `options=-c statement_timeout=…`.
    let separator = if url.contains('?') { '&' } else { '?' };
    let limited = format!("{url}{separator}options=-c%20statement_timeout%3D200");
    let limited = Db::connect(&limited).unwrap();
    let started = std::time::Instant::now();
    let ended = limited
        .batch_execute("SELECT pg_sleep(2)")
        .await
        .unwrap_err();
    assert!(started.elapsed() < std::time::Duration::from_millis(1500));
    assert!(ended.to_string().contains("statement timeout"), "{ended}");
    // Busy, as a pool without a free connection.
    assert!(ended.is_timeout());
    assert_eq!(ApiError::from(ended).status(), 503);

    // A size or a wait that is not a number is said before anything runs.
    unsafe {
        std::env::set_var("ZESTE_DB_POOL_SIZE", "many");
    }
    let problems = zeste::db::settings::problems();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("ZESTE_DB_POOL_SIZE"), "{problems:?}");
    assert!(Db::connect(&url).is_err());
}
