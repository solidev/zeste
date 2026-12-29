//! Large reads in chunks on PostgreSQL (`db.chunks`): the chunks' sizes
//! and queries counted, a filter, a `select`, a UUID key, rows deleted
//! and inserted during the walk, a write in the loop, the query's limit,
//! an offset refused, a transaction.
//!
//! Runs when `ZESTE_TEST_DATABASE_URL` is set.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use zeste::db::observe::{Observe, Statement};
use zeste::db::types::Uuid;
use zeste::prelude::*;

#[derive(Debug, Clone, Model)]
#[model(table = "chk_line")]
pub struct Line {
    pub id: LineId,
    pub n: i32,
}

#[derive(Debug, Clone, Model)]
#[model(table = "chk_note", key = Uuid)]
pub struct Note {
    pub id: NoteId,
    pub n: i32,
}

/// Counts the statements that read `chk_line`.
#[derive(Default)]
struct Reads(AtomicUsize);

impl Observe for Reads {
    fn statement(&self, statement: &Statement<'_>) {
        if statement.table == Some("chk_line") && !statement.kind.writes() {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
}

/// A schema with `rows` lines numbered from 1, the reads counted.
async fn lines(name: &str, rows: i32) -> Option<(Db, Arc<Reads>)> {
    let url = zeste::db::testing::database_url()?;
    let db = Db::connect_fresh_schema(&url, name).await.unwrap();
    db.batch_execute(&zeste::schema::ddl(&[
        zeste::schema::Table::of::<Line>(),
        zeste::schema::Table::of::<Note>(),
    ]))
    .await
    .unwrap();
    db.batch_execute(&format!(
        "INSERT INTO chk_line (id, n) SELECT i, i FROM generate_series(1, {rows}) AS i"
    ))
    .await
    .unwrap();
    let reads = Arc::new(Reads::default());
    db.observe(reads.clone());
    Some((db, reads))
}

/// Every chunk's `n`, chunk by chunk.
async fn walk<Out>(db: &Db, query: &Query<Line, Out>, size: u32) -> Vec<Vec<i32>>
where
    Out: zeste::query::ChunkRow<Line, Row = Line>,
{
    let mut chunks = db.chunks(query, size);
    let mut out = Vec::new();
    while let Some(lines) = chunks.next().await.unwrap() {
        out.push(lines.iter().map(|l| l.n).collect());
    }
    out
}

#[tokio::test]
async fn chunks_of_a_table() {
    let Some((db, reads)) = lines("zeste_chunks_sizes", 10).await else {
        return;
    };
    // 10 rows by 3: 3, 3, 3, 1, in four queries; the query's own order
    // is replaced by the key's.
    let query = Query::<Line>::new().order_by([Line::n().desc()]);
    let chunks = walk(&db, &query, 3).await;
    assert_eq!(
        chunks,
        [vec![1, 2, 3], vec![4, 5, 6], vec![7, 8, 9], vec![10]]
    );
    assert_eq!(reads.0.swap(0, Ordering::SeqCst), 4);
    // 9 by 3: three full chunks, then an empty one to know it is over.
    let nine = Query::<Line>::new().filter(Line::n().le(9));
    assert_eq!(walk(&db, &nine, 3).await.len(), 3);
    assert_eq!(reads.0.swap(0, Ordering::SeqCst), 4);
    // A filter, and the limit as the total read.
    let even = Query::<Line>::new()
        .filter(Line::n().in_([2, 4, 6, 8]))
        .limit(3);
    assert_eq!(walk(&db, &even, 2).await, [vec![2, 4], vec![6]]);
    // A size of 0 is read as 1.
    assert_eq!(
        walk(&db, &nine.clone().limit(2), 0).await,
        [vec![1], vec![2]]
    );
    // Nothing to read: no chunk.
    let none = Query::<Line>::new().filter(Line::n().gt(100));
    assert!(walk(&db, &none, 3).await.is_empty());
}

#[tokio::test]
async fn chunks_of_a_select() {
    let Some((db, _)) = lines("zeste_chunks_select", 5).await else {
        return;
    };
    let query = Query::<Line>::new().select((Line::n(), Line::n() * 10));
    let mut chunks = db.chunks(&query, 2);
    let mut read: Vec<(i32, i32)> = Vec::new();
    while let Some(rows) = chunks.next().await.unwrap() {
        read.extend(rows);
    }
    assert_eq!(read, [(1, 10), (2, 20), (3, 30), (4, 40), (5, 50)]);
    // The key selected too: read as asked, and once more apart.
    let keyed = Query::<Line>::new().select((Line::id(), Line::n()));
    let first = db.chunks(&keyed, 2).next().await.unwrap().unwrap();
    assert_eq!(first[1], (LineId::new(2), 2));
    // A `Row` of one's own.
    #[derive(Debug, zeste::Row)]
    #[row(of = Line)]
    struct Tenfold {
        #[row(expr = Line::n() * 10)]
        tens: i32,
    }
    let mut chunks = db.chunks(&Query::<Line>::new().select(Tenfold::columns()), 4);
    let last = chunks.next().await.unwrap().unwrap();
    assert_eq!(
        last.iter().map(|r| r.tens).collect::<Vec<_>>(),
        [10, 20, 30, 40]
    );
}

#[tokio::test]
async fn a_walk_sees_the_table_as_it_goes() {
    let Some((db, _)) = lines("zeste_chunks_changes", 6).await else {
        return;
    };
    let query = Query::<Line>::new();
    let mut chunks = db.chunks(&query, 2);
    let mut seen = Vec::new();
    while let Some(lines) = chunks.next().await.unwrap() {
        seen.extend(lines.iter().map(|l| l.n));
        if seen.len() == 2 {
            // Written in the loop with the same `db`: a row before the
            // walk's place, one deleted ahead, one added at the end.
            db.batch_execute(
                "UPDATE chk_line SET n = -n WHERE id = 1;
                 DELETE FROM chk_line WHERE id = 4;
                 INSERT INTO chk_line (id, n) VALUES (7, 7);",
            )
            .await
            .unwrap();
        }
    }
    assert_eq!(seen, [1, 2, 3, 5, 6, 7]);
}

#[tokio::test]
async fn uuid_keys_an_offset_and_a_transaction() {
    let Some((db, _)) = lines("zeste_chunks_uuid", 4).await else {
        return;
    };
    db.batch_execute(
        "INSERT INTO chk_note (id, n) SELECT gen_random_uuid(), i FROM generate_series(1, 5) AS i",
    )
    .await
    .unwrap();
    let mut chunks = db.chunks(&Query::<Note>::new(), 2);
    let mut keys = Vec::new();
    while let Some(notes) = chunks.next().await.unwrap() {
        keys.extend(notes.iter().map(|n| n.id));
    }
    assert_eq!(keys.len(), 5);
    assert!(keys.windows(2).all(|w| w[0] < w[1]), "in the key's order");
    // An offset: refused at the first chunk.
    let error = db
        .chunks(&Query::<Line>::new().offset(1), 2)
        .next()
        .await
        .unwrap_err();
    assert!(
        error.to_string().contains("an offset skips rows"),
        "{error}"
    );
    // In a transaction: its own writes seen.
    let tx = db.begin().await.unwrap();
    tx.db()
        .batch_execute("DELETE FROM chk_line WHERE id > 2")
        .await
        .unwrap();
    assert_eq!(walk(tx.db(), &Query::<Line>::new(), 5).await, [vec![1, 2]]);
    tx.rollback().await.unwrap();
}
