//! Texts found by a trigram index (`.similar_to(text, threshold)`): the
//! index used, the threshold held, two of them in one query, and the
//! setting they need sent for their transaction alone.
//!
//! Runs when `ZESTE_TEST_DATABASE_URL` is set.
#![cfg(feature = "trigram")]

use zeste::prelude::*;

#[derive(Debug, Clone, Model)]
#[model(table = "sim_shop")]
#[index(name = "sim_shop_name_trgm", sql = "USING gin (name gin_trgm_ops)")]
pub struct Shop {
    pub id: i64,
    pub name: String,
    pub town: Option<String>,
}

async fn schema(name: &str) -> Option<Db> {
    let url = zeste::db::testing::database_url()?;
    let db = Db::connect_fresh_schema(&url, name).await.unwrap();
    // In `public`, which every test's `search_path` keeps; one at a time.
    db.batch_execute(
        "SELECT pg_advisory_xact_lock(7226392130127071);
         CREATE EXTENSION IF NOT EXISTS pg_trgm WITH SCHEMA public;",
    )
    .await
    .unwrap();
    db.batch_execute(
        "CREATE TABLE sim_shop (id bigint PRIMARY KEY, name text NOT NULL, town text);
         INSERT INTO sim_shop
         SELECT n, md5(n::text), CASE WHEN n % 2 = 0 THEN 'Rennes' END
         FROM generate_series(1, 20000) AS n;
         INSERT INTO sim_shop VALUES
             (30001, 'primeurs du port', 'Brest'), (30002, 'primeur du port', NULL),
             (30003, 'les primeurs', 'Rennes');
         CREATE INDEX sim_shop_name_trgm ON sim_shop USING gin (name gin_trgm_ops);
         ANALYZE sim_shop;",
    )
    .await
    .unwrap();
    Some(db)
}

fn similar(cond: Cond) -> Query<Shop> {
    Query::<Shop>::new()
        .filter(cond)
        .order_by([Shop::id().asc()])
}

async fn ids(db: &Db, cond: Cond) -> Vec<i64> {
    let rows = db.all(&similar(cond)).await.unwrap();
    rows.into_iter().map(|shop| shop.id).collect()
}

/// The threshold of the connection's `%`: PostgreSQL's own is 0.3.
async fn threshold(db: &Db) -> String {
    let rows: Vec<(String,)> = db
        .query_sql("SELECT show_limit()::text", &[])
        .await
        .unwrap();
    rows[0].0.clone()
}

#[tokio::test]
async fn the_threshold_is_held_and_leaves_nothing() {
    let Some(db) = schema("zeste_similar_to").await else {
        return;
    };
    let near = |t| Shop::name().similar_to("primeurs du port", t);
    // Above PostgreSQL's own threshold and under it.
    assert_eq!(ids(&db, near(0.9)).await, [30_001]);
    assert_eq!(ids(&db, near(0.6)).await, [30_001, 30_002]);
    assert_eq!(ids(&db, near(0.2)).await, [30_001, 30_002, 30_003]);
    // The exact one is kept: `similarity(..).ge(..)` says the same.
    for t in [0.05_f32, 0.2, 0.35, 0.7] {
        let read = Shop::name().similarity("primeurs du port").ge(t);
        assert_eq!(ids(&db, near(t)).await, ids(&db, read).await, "{t}");
    }
    // Out of 0 to 1, brought back in it.
    assert_eq!(ids(&db, near(7.0)).await, [30_001]);
    assert_eq!(ids(&db, near(f32::NAN)).await, [30_001]);
    assert_eq!(ids(&db, near(-1.0)).await.len(), 20_003);
    for _ in 0..3 {
        assert_eq!(threshold(&db).await, "0.3");
    }
    assert_eq!(db.count(&similar(near(0.6))).await.unwrap(), 2);
}

/// The index finds the rows, whatever holds the condition: `EXPLAIN` under
/// the setting the statement carries.
#[tokio::test]
async fn its_index_is_used() {
    let Some(db) = schema("zeste_similar_to_index").await else {
        return;
    };
    let query = similar(Shop::name().similar_to("primeurs du port", 0.6));
    let sql = query.to_sql().unwrap();
    assert!(sql.text.contains("\"name\" % $1 AND similarity"), "{sql}");
    assert_eq!(sql.settings[0].0, "pg_trgm.similarity_threshold");
    assert!(
        sql.to_string()
            .contains("SET LOCAL pg_trgm.similarity_threshold")
    );
    let lines: Vec<(String,)> = db
        .query_sql(&format!("EXPLAIN {}", sql.text), &sql.params)
        .await
        .unwrap();
    let plan = format!("{lines:?}");
    assert!(plan.contains("sim_shop_name_trgm"), "{plan}");
    assert!(db.estimate(&query).await.unwrap() < 1_000);
}

/// Two thresholds: the lowest is sent, each is held. A nullable text, a
/// sub-query, a negation, a write.
#[tokio::test]
async fn several_in_a_statement() {
    let Some(db) = schema("zeste_similar_to_two").await else {
        return;
    };
    let near = |t| Shop::name().similar_to("primeurs du port", t);
    let town = Shop::town().similar_to("Rennes", 0.8);
    assert_eq!(ids(&db, near(0.2) & town.clone()).await, [30_003]);
    assert_eq!(
        ids(&db, near(0.9) | (near(0.2) & town)).await,
        [30_001, 30_003]
    );
    let sub = Shop::id().in_sub(similar(near(0.6)).reorder([]).select(Shop::id()));
    assert_eq!(ids(&db, sub).await, [30_001, 30_002]);
    let kept = !near(0.6) & Shop::id().gt(30_000);
    assert_eq!(ids(&db, kept).await, [30_003]);
    let update = Update::<Shop>::new()
        .set(Shop::town(), "Quimper".to_owned())
        .filter(near(0.6));
    assert_eq!(db.execute(&update).await.unwrap(), 2);
    let delete = Delete::<Shop>::new().filter(near(0.2));
    assert_eq!(db.delete(&delete).await.unwrap(), 3);
    assert_eq!(threshold(&db).await, "0.3");
}

/// In a transaction the setting is the transaction's; a stream open in it
/// keeps its own from one fetch to the next.
#[tokio::test]
async fn in_a_transaction() {
    let Some(db) = schema("zeste_similar_to_tx").await else {
        return;
    };
    let near = |t| similar(Shop::name().similar_to("primeurs du port", t));
    let tx = db.begin().await.unwrap();
    let mut rows = tx.db().stream(&near(0.2)).fetching(1);
    let mut read = Vec::new();
    while let Some(shop) = rows.next().await.unwrap() {
        read.push(shop.id);
        assert_eq!(tx.db().all(&near(0.9)).await.unwrap().len(), 1);
    }
    assert_eq!(read, [30_001, 30_002, 30_003]);
    tx.commit().await.unwrap();
    assert_eq!(threshold(&db).await, "0.3");
    let quick = db.within(std::time::Duration::from_secs(20));
    assert_eq!(quick.all(&near(0.6)).await.unwrap().len(), 2);
}
