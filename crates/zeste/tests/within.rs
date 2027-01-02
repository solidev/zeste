//! A limit of time on each statement (`Db::within`): outside a
//! transaction, in one, on a pinned test connection; the request's
//! settings still there, the limit gone after; the 503 of a time-out.
//!
//! Runs when `ZESTE_TEST_DATABASE_URL` is set.

use std::time::Duration;

use zeste::api::ApiError;
use zeste::db::{Error, Locals};
use zeste::prelude::*;

#[derive(Debug, Clone, Model)]
#[model(table = "within_item")]
pub struct Item {
    pub id: i64,
    #[column(max_length = 20)]
    pub name: String,
}

const SLOW: &str = "SELECT pg_sleep(5)::text";

/// A schema of its own; `pinned`: read through one test connection.
async fn schema(name: &str, pinned: bool) -> Option<Db> {
    let url = zeste::db::testing::database_url()?;
    let db = Db::connect_fresh_schema(&url, name).await.unwrap();
    db.batch_execute(&zeste::schema::ddl(&[zeste::schema::Table::of::<Item>()]))
        .await
        .unwrap();
    match pinned {
        true => Some(Db::pinned(&url, name).await.unwrap()),
        false => Some(db),
    }
}

/// The limit a statement of `db` runs under.
async fn limit(db: &Db) -> String {
    setting(db, "statement_timeout").await
}

async fn setting(db: &Db, name: &str) -> String {
    let rows: Vec<(Option<String>,)> = db
        .query_sql(
            "SELECT current_setting($1, true)",
            &[zeste::query::Value::from(name)],
        )
        .await
        .unwrap();
    rows[0].0.clone().unwrap_or_default()
}

async fn slow(db: &Db) -> Result<Vec<(String,)>, Error> {
    db.query_sql(SLOW, &[]).await
}

fn insert(name: &str) -> Insert<Item> {
    Insert::<Item>::new().value(Item::name(), name)
}

/// Each way a statement is sent ends at the limit, and leaves nothing.
async fn outside_a_transaction(db: &Db) {
    let quick = db.within(Duration::from_millis(80));
    assert_eq!(limit(&quick).await, "80ms");
    let started = std::time::Instant::now();
    let error = slow(&quick).await.unwrap_err();
    assert!(error.is_timeout(), "{error}");
    let by_hand = quick.execute_sql(SLOW, &[]).await.unwrap_err();
    assert!(by_hand.is_timeout(), "{by_hand}");
    let batch = quick.batch_execute(SLOW).await.unwrap_err();
    assert!(batch.is_timeout(), "{batch}");
    assert!(started.elapsed() < Duration::from_secs(4));
    // The connections come back without it.
    for _ in 0..3 {
        assert_eq!(limit(db).await, "0");
    }
    // Another error is not a time-out, and what succeeds is kept.
    let wrong = quick.query_sql::<(i64,)>("SELECT 1 / 0", &[]).await;
    assert!(!wrong.unwrap_err().is_timeout());
    quick.insert(&insert("kept")).await.unwrap();
    assert_eq!(quick.count(&Query::<Item>::new()).await.unwrap(), 1);
    let names: Vec<(String,)> = quick
        .rows(&Query::<Item>::new().select(Item::name()))
        .await
        .unwrap();
    assert_eq!(names, [("kept".to_owned(),)]);
}

/// In a transaction: a time-out undone alone, the transaction going on
/// under the limit it had.
async fn in_a_transaction(db: &Db) {
    let tx = db.begin().await.unwrap();
    let inside = tx.db();
    inside
        .batch_execute("SET LOCAL statement_timeout = '7s'")
        .await
        .unwrap();
    inside.insert(&insert("before")).await.unwrap();
    let quick = inside.within(Duration::from_millis(80));
    assert_eq!(limit(&quick).await, "80ms");
    assert_eq!(limit(inside).await, "7s");
    assert!(slow(&quick).await.unwrap_err().is_timeout());
    assert_eq!(limit(inside).await, "7s");
    quick.insert(&insert("within")).await.unwrap();
    // (A pinned connection's transaction would keep this one.)
    inside
        .batch_execute("SET LOCAL statement_timeout = 0")
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let names = Query::<Item>::new()
        .filter(Item::name().in_(["before", "within"]))
        .count();
    let count: Vec<(i64,)> = db.rows(&names).await.unwrap();
    assert_eq!(count, [(2,)]);
}

/// `begin` under a limit: the transaction's statements have it, one
/// inside puts back the limit it found.
async fn a_transaction_begun_under_it(db: &Db) {
    let tx = db.within(Duration::from_secs(9)).begin().await.unwrap();
    assert_eq!(limit(tx.db()).await, "9s");
    let nested = tx.db().within(Duration::from_secs(3)).begin().await;
    let nested = nested.unwrap();
    assert_eq!(limit(nested.db()).await, "3s");
    nested.commit().await.unwrap();
    assert_eq!(limit(tx.db()).await, "9s");
    let dropped = tx.db().within(Duration::from_secs(3)).begin().await;
    drop(dropped.unwrap());
    assert_eq!(limit(tx.db()).await, "9s");
    tx.commit().await.unwrap();
    assert_eq!(limit(db).await, "0");
}

/// The request's settings reach a read under a limit, in and out of a
/// transaction, and a stream's rows come through it.
async fn with_the_rest(db: &Db) {
    let alice = db.with_locals(Locals::new().set("app.user_id", 42_i64));
    let quick = alice.within(Duration::from_secs(5));
    assert_eq!(setting(&quick, "app.user_id").await, "42");
    let tx = alice.begin().await.unwrap();
    let inside = tx.db().within(Duration::from_secs(5));
    assert_eq!(setting(&inside, "app.user_id").await, "42");
    let query = Query::<Item>::new().order_by([Item::id().asc()]);
    let expected = db.all(&query).await.unwrap().len();
    for db in [&quick, &inside] {
        let mut rows = db.stream(&query);
        let mut read = 0;
        while rows.next().await.unwrap().is_some() {
            read += 1;
        }
        assert_eq!(read, expected);
    }
    tx.commit().await.unwrap();
}

async fn all(db: &Db) {
    outside_a_transaction(db).await;
    in_a_transaction(db).await;
    a_transaction_begun_under_it(db).await;
    with_the_rest(db).await;
}

#[tokio::test]
async fn on_a_pool() {
    if let Some(db) = schema("zeste_within", false).await {
        all(&db).await;
    }
}

#[tokio::test]
async fn on_a_pinned_connection() {
    if let Some(db) = schema("zeste_within_pinned", true).await {
        all(&db).await;
    }
}

#[tokio::test]
async fn a_time_out_is_a_503() {
    let Some(db) = schema("zeste_within_api", false).await else {
        return;
    };
    let error = slow(&db.within(Duration::from_millis(50))).await;
    let error = ApiError::from(error.unwrap_err());
    assert_eq!(error.status(), 503);
    assert_eq!(
        error.body(),
        ApiError::from(Error::Pool(String::new())).body()
    );
    let wrong = db.query_sql::<(i64,)>("SELECT 1 / 0", &[]).await;
    assert_eq!(ApiError::from(wrong.unwrap_err()).status(), 500);
}
