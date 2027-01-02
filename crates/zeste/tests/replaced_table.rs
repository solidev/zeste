//! A table replaced while it is read: the new one built in a schema
//! beside it, then swapped in. The book's page "Replacing a table while it
//! is read" shows this code.
//!
//! Runs when `ZESTE_TEST_DATABASE_URL` is set.
#![cfg(feature = "testing")]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use zeste::db::Error;
use zeste::prelude::*;

/// A company, as the register publishes it every month.
#[derive(Debug, Clone, Model)]
#[model(table = "company")]
#[index(name = "company_zip", on(zip))]
pub struct Company {
    pub id: i64,
    pub name: String,
    pub zip: String,
}

// ANCHOR: prepare
/// The schema where the new table is built, beside the one served.
const NEW: &str = "company_new";

/// The empty table: the columns and the key of the one served, no other
/// index yet.
async fn prepare(db: &Db) -> Result<(), Error> {
    db.batch_execute(&format!(
        "DROP SCHEMA IF EXISTS {NEW} CASCADE;
         CREATE SCHEMA {NEW};
         CREATE TABLE {NEW}.company (LIKE company INCLUDING DEFAULTS
             INCLUDING IDENTITY INCLUDING CONSTRAINTS INCLUDING STORAGE);
         ALTER TABLE {NEW}.company ADD PRIMARY KEY (id);"
    ))
    .await
}
// ANCHOR_END: prepare

// ANCHOR: load
/// The rows, then the indexes, then what the planner knows of them. `new`
/// is `Db::connect_with_schema(&url, NEW)`: the models' tables are the new
/// ones there.
async fn load(new: &Db, companies: &[Company]) -> Result<(), Error> {
    for batch in companies.chunks(50_000) {
        new.bulk_restore(batch).await?;
    }
    new.batch_execute("CREATE INDEX company_zip ON company (zip)")
        .await?;
    new.batch_execute("ANALYZE company").await
}
// ANCHOR_END: load

// ANCHOR: swap
/// Serves the new table in place of the one of the schema `live`
/// (`public`). While long requests read the old one, it is tried again:
/// waiting for them would keep every request that follows waiting too.
async fn swap(db: &Db, live: &str) -> Result<(), Error> {
    let sql = format!(
        "SET LOCAL lock_timeout = '1s';
         LOCK TABLE {live}.company IN ACCESS EXCLUSIVE MODE;
         DROP TABLE {live}.company;
         ALTER TABLE {NEW}.company SET SCHEMA {live};
         DROP SCHEMA {NEW};"
    );
    for _ in 0..60 {
        let tx = db.begin().await?;
        let error = match tx.db().batch_execute(&sql).await {
            Ok(()) => return tx.commit().await,
            Err(error) => error,
        };
        tx.rollback().await?;
        // 55P03: the lock was not given in time.
        if !matches!(error.sql_state(), Some(("55P03", _))) {
            return Err(error);
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    Err(Error::Config("the table is read without a pause".into()))
}
// ANCHOR_END: swap

fn companies(name: &str, ids: std::ops::Range<i64>) -> Vec<Company> {
    let company = |id| Company {
        id,
        name: format!("{name} {id}"),
        zip: format!("{:05}", id % 1_000),
    };
    ids.map(company).collect()
}

#[tokio::test]
async fn a_table_replaced_while_it_is_read() {
    const LIVE: &str = "zeste_replaced";
    let app = zeste::Application::new("Register", "1");
    let Some(db) = zeste::testing::fresh_schema(&app, LIVE).await else {
        return;
    };
    let tables = [zeste::schema::Table::of::<Company>()];
    db.batch_execute(&zeste::schema::ddl(&tables))
        .await
        .unwrap();
    db.bulk_restore(&companies("old", 1..3_001)).await.unwrap();

    let url = std::env::var("ZESTE_TEST_DATABASE_URL").unwrap();
    let new = Db::connect_with_schema(&url, NEW).unwrap();
    prepare(&db).await.unwrap();
    load(&new, &companies("new", 1..5_001)).await.unwrap();
    assert_eq!(db.count(&Query::<Company>::new()).await.unwrap(), 3_000);

    // Requests that go on reading, by statements the pool has prepared.
    let stop = Arc::new(AtomicBool::new(false));
    let readers = (0..4).map(|_| {
        let (db, stop) = (db.clone(), stop.clone());
        tokio::spawn(async move {
            let query = Query::<Company>::new().filter(Company::zip().eq("00007"));
            while !stop.load(Ordering::Relaxed) {
                let found = db.all(&query).await.unwrap();
                let whole =
                    |name, n| found.len() == n && found.iter().all(|c| c.name.starts_with(name));
                assert!(whole("old", 3) || whole("new", 5), "{found:?}");
            }
        })
    });
    let readers: Vec<_> = readers.collect();
    // One reads for longer than the lock is waited for: tried again.
    let long = db.begin().await.unwrap();
    long.db().count(&Query::<Company>::new()).await.unwrap();
    let release = async {
        tokio::time::sleep(Duration::from_millis(1_500)).await;
        long.commit().await
    };
    let (swapped, released) = tokio::join!(swap(&db, LIVE), release);
    released.unwrap();
    swapped.unwrap();
    assert_eq!(db.count(&Query::<Company>::new()).await.unwrap(), 5_000);
    stop.store(true, Ordering::Relaxed);
    for reader in readers {
        reader.await.unwrap();
    }

    // The key goes on, the index is there under its name, nothing is left.
    let one = Company {
        id: 0,
        ..companies("later", 0..1).remove(0)
    };
    assert_eq!(one.insert(&db).await.unwrap().id, 5_001);
    let (index, left): (Option<String>, Option<String>) = db
        .query_sql(
            "SELECT to_regclass('zeste_replaced.company_zip')::text, to_regnamespace('company_new')::text",
            &[],
        )
        .await
        .unwrap()
        .remove(0);
    assert_eq!((index.as_deref(), left), (Some("company_zip"), None));
}
