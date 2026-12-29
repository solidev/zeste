//! Rows as they come on PostgreSQL (`db.stream`): the query's order kept,
//! 10,000 rows by batches, other statements between two batches, the
//! connection given back at the end and when the stream is dropped early,
//! a stream inside a transaction and on a test's pinned connection, a
//! tuple's rows, a query's error.
//!
//! Runs when `ZESTE_TEST_DATABASE_URL` is set.

use zeste::prelude::*;

#[derive(Debug, Clone, Model)]
#[model(table = "str_line")]
pub struct Line {
    pub id: LineId,
    pub n: i32,
}

/// A schema with `rows` lines numbered from 1.
async fn lines(name: &str, rows: i32) -> Option<Db> {
    let url = zeste::db::testing::database_url()?;
    let db = Db::connect_fresh_schema(&url, name).await.unwrap();
    db.batch_execute(&zeste::schema::ddl(&[zeste::schema::Table::of::<Line>()]))
        .await
        .unwrap();
    db.batch_execute(&format!(
        "INSERT INTO str_line (id, n) SELECT i, i FROM generate_series(1, {rows}) AS i"
    ))
    .await
    .unwrap();
    Some(db)
}

/// Every connection of the pool idle again (a dropped stream gives its
/// back from a task: waited for a little).
async fn all_idle(db: &Db) -> bool {
    for _ in 0..50 {
        let status = db.pool_status().unwrap();
        if status.available == status.size {
            return true;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    false
}

#[tokio::test]
async fn a_stream_keeps_the_order_and_gives_its_connection_back() {
    let Some(db) = lines("zeste_stream_order", 10_000).await else {
        return;
    };
    let query = Query::<Line>::new().order_by([Line::n().desc()]);
    let mut batches = db.stream(&query).fetching(700).batches(1_000);
    let (mut seen, mut sizes) = (Vec::new(), Vec::new());
    while let Some(batch) = batches.next().await.unwrap() {
        sizes.push(batch.len());
        seen.extend(batch.iter().map(|line| line.n));
        // Another statement between two batches (a loader's).
        let count = db.count(&Query::<Line>::new()).await.unwrap();
        assert_eq!(count, 10_000);
    }
    assert_eq!(sizes, [1_000; 10]);
    assert_eq!(seen, (1..=10_000).rev().collect::<Vec<_>>());
    assert!(all_idle(&db).await);
    // One at a time, a filter.
    let mut rows = db.stream(
        &Query::<Line>::new()
            .filter(Line::n().le(3))
            .order_by([Line::n().asc()]),
    );
    let mut ones = Vec::new();
    while let Some(line) = rows.next().await.unwrap() {
        ones.push(line.n);
    }
    assert_eq!(ones, [1, 2, 3]);
    // Nothing: no row, no batch.
    let mut none = db.stream(&Query::<Line>::new().filter(Line::n().gt(20_000)));
    assert!(none.batch(10).await.unwrap().is_none());
}

#[tokio::test]
async fn a_stream_dropped_early_gives_its_connection_back() {
    let Some(db) = lines("zeste_stream_drop", 3_000).await else {
        return;
    };
    let mut rows = db.stream(&Query::<Line>::new()).fetching(100);
    assert!(rows.next().await.unwrap().is_some());
    let status = db.pool_status().unwrap();
    assert!(status.available < status.size, "{status:?}");
    drop(rows);
    assert!(all_idle(&db).await);
    // The pool still serves.
    assert_eq!(db.count(&Query::<Line>::new()).await.unwrap(), 3_000);
}

#[tokio::test]
async fn a_stream_in_a_transaction_sees_its_writes() {
    let Some(db) = lines("zeste_stream_tx", 5).await else {
        return;
    };
    let tx = db.begin().await.unwrap();
    tx.db()
        .execute_sql("UPDATE str_line SET n = n * 10", &[])
        .await
        .unwrap();
    let mut rows = tx
        .db()
        .stream(&Query::<Line>::new().order_by([Line::n().asc()]))
        .fetching(2);
    let mut seen = Vec::new();
    while let Some(line) = rows.next().await.unwrap() {
        seen.push(line.n);
        // The transaction serves other statements meanwhile.
        tx.db().count(&Query::<Line>::new()).await.unwrap();
    }
    assert_eq!(seen, [10, 20, 30, 40, 50]);
    tx.rollback().await.unwrap();
}

#[tokio::test]
async fn a_stream_on_a_pinned_connection() {
    let Some(url) = zeste::db::testing::database_url() else {
        return;
    };
    let db = Db::pinned(&url, "zeste_stream_pinned").await.unwrap();
    db.batch_execute(&zeste::schema::ddl(&[zeste::schema::Table::of::<Line>()]))
        .await
        .unwrap();
    db.batch_execute("INSERT INTO str_line (id, n) SELECT i, i FROM generate_series(1, 25) AS i")
        .await
        .unwrap();
    let mut batches = db
        .stream(&Query::<Line>::new().order_by([Line::n().asc()]))
        .batches(10);
    let mut sizes = Vec::new();
    while let Some(batch) = batches.next().await.unwrap() {
        sizes.push(batch.len());
        db.count(&Query::<Line>::new()).await.unwrap();
    }
    assert_eq!(sizes, [10, 10, 5]);
    // Dropped early, then the connection goes on.
    let mut rows = db.stream(&Query::<Line>::new()).fetching(5);
    rows.next().await.unwrap();
    drop(rows);
    assert_eq!(db.count(&Query::<Line>::new()).await.unwrap(), 25);
}

#[tokio::test]
async fn a_stream_of_a_select_and_an_error() {
    let Some(db) = lines("zeste_stream_select", 4).await else {
        return;
    };
    let query = Query::<Line>::new()
        .order_by([Line::n().asc()])
        .select((Line::n(), Line::n() * 10));
    let mut rows = db.stream_rows(&query);
    let mut read: Vec<(i32, i32)> = Vec::new();
    while let Some(row) = rows.next().await.unwrap() {
        read.push(row);
    }
    assert_eq!(read, [(1, 10), (2, 20), (3, 30), (4, 40)]);
    // A query PostgreSQL refuses: the error at the first read, the
    // connection given back.
    let broken = Query::<Line>::new().select((Line::n() / 0,));
    let mut rows = db.stream_rows::<(i32,)>(&broken);
    assert!(rows.next().await.is_err());
    drop(rows);
    assert!(all_idle(&db).await);
}
