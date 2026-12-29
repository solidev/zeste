//! pgvector's distances on PostgreSQL: ordered by, filtered on, a
//! `halfvec` beside a `vector`; indexes declared on the model serving
//! the order, one on a column without a dimension among them.
//!
//! Runs when `ZESTE_TEST_DATABASE_URL` is set and the server has pgvector
//! (`docker/db`); skipped otherwise, saying so.
#![cfg(feature = "vector")]

use zeste::db::types::{HalfVec, Vector};
use zeste::prelude::*;

// Two indexes for the cosine distance: clippy finds `cosine` twice in
// the struct's attributes (as it finds a column in two `#[index(on(..))]`).
#[allow(clippy::duplicated_attributes)]
#[derive(Debug, Clone, Model)]
#[model(table = "vec_chunk")]
#[index(hnsw(embedding, cosine), m = 16, ef_construction = 64)]
#[index(ivfflat(half, l2), lists = 2)]
#[index(
    hnsw(free, cosine),
    dimensions = 3,
    where = "model = 'small'",
    name = "vec_chunk_free_small"
)]
pub struct Chunk {
    pub id: i64,
    pub label: String,
    #[column(sql = "vector(3)")]
    pub embedding: Option<Vector>,
    #[column(sql = "halfvec(3)")]
    pub half: Option<HalfVec>,
    /// A vector of any dimension, and the model that made it.
    #[column(sql = "vector")]
    pub free: Option<Vector>,
    pub model: String,
}

async fn schema(name: &str) -> Option<Db> {
    let url = zeste::db::testing::database_url()?;
    let db = Db::connect_fresh_schema(&url, name)
        .await
        .expect("a schema");
    let available: Vec<(i64,)> = db
        .query_sql(
            "SELECT count(*) FROM pg_available_extensions WHERE name = 'vector'",
            &[],
        )
        .await
        .unwrap();
    if available[0].0 == 0 {
        eprintln!("no pgvector on this server (docker/db has it): skipped");
        return None;
    }
    db.batch_execute(
        "SELECT pg_advisory_xact_lock(7226392130127071);
         CREATE EXTENSION IF NOT EXISTS vector WITH SCHEMA public;",
    )
    .await
    .unwrap();
    db.batch_execute(&zeste::schema::ddl(&[zeste::schema::Table::of::<Chunk>()]))
        .await
        .unwrap();
    db.batch_execute(
        "INSERT INTO vec_chunk (id, label, embedding, half, free, model) VALUES
         (1, 'east', '[1,0,0]', '[1,0,0]', '[1,0,0]', 'small'),
         (2, 'north-east', '[1,1,0]', '[1,1,0]', '[1,1,0]', 'small'),
         (3, 'north', '[0,1,0]', '[0,1,0]', '[0,1,0,0]', 'large'),
         (4, 'west', '[-1,0,0]', '[-1,0,0]', '[-1,0,0]', 'small'),
         (5, 'none', NULL, NULL, NULL, 'small')",
    )
    .await
    .unwrap();
    Some(db)
}

async fn ids(db: &Db, q: Query<Chunk>) -> Vec<i64> {
    db.all(&q)
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.id)
        .collect()
}

fn east() -> Vector {
    Vector(vec![2.0, 0.1, 0.0])
}

#[tokio::test]
async fn distances_order_and_filter() {
    let Some(db) = schema("zeste_vectors_distances").await else {
        return;
    };
    let q = east();
    let by = |d: Typed<f64, Null>| Query::<Chunk>::new().order_by([d.asc()]).limit(4);
    // The closest first, whatever the distance; a row without a vector last.
    assert_eq!(
        ids(&db, by(Chunk::embedding().cosine_distance(&q))).await,
        [1, 2, 3, 4]
    );
    assert_eq!(
        ids(&db, by(Chunk::embedding().l2_distance(&q))).await,
        [1, 2, 3, 4]
    );
    assert_eq!(
        ids(&db, by(Chunk::embedding().l1_distance(&q))).await,
        [1, 2, 3, 4]
    );
    // The largest product first: north-east's (2.1) before east's (2).
    assert_eq!(
        ids(&db, by(Chunk::embedding().max_inner_product(&q))).await,
        [2, 1, 3, 4]
    );
    // Close enough: east and north-east (cosine distance under 0.5).
    let near = Query::<Chunk>::new()
        .filter(Chunk::embedding().cosine_distance(q).lt(0.5))
        .order_by([Chunk::id().asc()]);
    assert_eq!(ids(&db, near).await, [1, 2]);
}

#[tokio::test]
async fn half_vectors_and_row_to_row() {
    let Some(db) = schema("zeste_vectors_half").await else {
        return;
    };
    let q = HalfVec::from(east());
    let order = Query::<Chunk>::new()
        .order_by([Chunk::half().cosine_distance(&q).asc()])
        .limit(2);
    assert_eq!(ids(&db, order).await, [1, 2]);
    let read = db
        .first(&Query::<Chunk>::new().filter(Chunk::id().eq(2)))
        .await;
    let half = read.unwrap().unwrap().half.unwrap();
    assert_eq!(half.0, [1.0, 1.0, 0.0]);
    // Two columns of a row: the vector against its own halfvec, cast.
    let same = Query::<Chunk>::new()
        .filter(Chunk::half().l2_distance(Chunk::half()).eq(0.0))
        .order_by([Chunk::id().asc()]);
    assert_eq!(ids(&db, same).await, [1, 2, 3, 4]);
}

/// The plan of `q`, sequential scans turned off (five rows: one is
/// cheaper than any index).
async fn plan(db: &Db, q: Query<Chunk>) -> String {
    let sql = q.to_sql().unwrap();
    let tx = db.begin().await.unwrap();
    tx.db()
        .batch_execute("SET LOCAL enable_seqscan = off")
        .await
        .unwrap();
    let plan: Vec<(String,)> = tx
        .db()
        .query_sql(&format!("EXPLAIN {}", sql.text), &sql.params)
        .await
        .unwrap();
    plan.into_iter()
        .map(|(line,)| line)
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::test]
async fn the_models_indexes_serve_the_order() {
    let Some(db) = schema("zeste_vectors_index").await else {
        return;
    };
    let hnsw = Query::<Chunk>::new()
        .order_by([Chunk::embedding().cosine_distance(east()).asc()])
        .limit(2);
    let plan_hnsw = plan(&db, hnsw).await;
    assert!(
        plan_hnsw.contains("vec_chunk_embedding_hnsw_idx"),
        "{plan_hnsw}"
    );
    let ivfflat = Query::<Chunk>::new()
        .order_by([Chunk::half().l2_distance(HalfVec::from(east())).asc()])
        .limit(2);
    let plan_ivfflat = plan(&db, ivfflat).await;
    assert!(
        plan_ivfflat.contains("vec_chunk_half_ivfflat_idx"),
        "{plan_ivfflat}"
    );
    // A column without a dimension: the partial index of one model, on
    // the vector cast to its dimension, serves the same expression.
    let free = Query::<Chunk>::new()
        .filter(Chunk::model().eq("small"))
        .order_by([Chunk::free()
            .with_dimensions(3)
            .cosine_distance(east())
            .asc()])
        .limit(2);
    let plan_free = plan(&db, free.clone()).await;
    assert!(plan_free.contains("vec_chunk_free_small"), "{plan_free}");
    let found: Vec<i64> = db.all(&free).await.unwrap().iter().map(|c| c.id).collect();
    assert_eq!(found, [1, 2]);
}

/// A filter that keeps rows far from the query: a narrow scan of the
/// index finds none of them, an iterative one goes on until it does.
#[tokio::test]
async fn an_iterative_scan_finds_what_the_filter_keeps() {
    use zeste::query::vector::{Iterative, VectorScan};
    let Some(db) = schema("zeste_vectors_scan").await else {
        return;
    };
    let west = || {
        Query::<Chunk>::new()
            .filter(Chunk::label().eq("west"))
            .order_by([Chunk::embedding().cosine_distance(east()).asc()])
            .limit(1)
    };
    let narrow = || VectorScan::hnsw().ef_search(1);
    let tx = db.begin().await.unwrap();
    tx.db()
        .batch_execute("SET LOCAL enable_seqscan = off")
        .await
        .unwrap();
    // A narrow scan usually misses it, but not always: HNSW draws each
    // row's level at random when it builds the graph, so a build may put
    // the row in reach of one candidate (the CI's did, twice).
    let found = ids(tx.db(), west().vector_scan(narrow())).await;
    assert!(found.is_empty() || found == [4], "{found:?}");
    let iterative = narrow().iterative(Iterative::Strict);
    assert_eq!(ids(tx.db(), west().vector_scan(iterative)).await, [4]);
    tx.rollback().await.unwrap();
    // Outside a transaction: zeste opens one for the settings.
    let wide = VectorScan::hnsw().ef_search(100);
    assert_eq!(ids(&db, west().vector_scan(wide)).await, [4]);
}

/// What the chunks resource sends.
#[zeste::serializer(model = Chunk, fields(id, label))]
pub struct ChunkOut {}

/// The chunks a user may see: every one but north-east, as rights would
/// hide it; `similar` by the cosine distance.
#[derive(zeste::Resource)]
#[resource(model = Chunk, path = "chunks", out = ChunkOut,
           query = Query::new().filter(Chunk::label().ne("north-east")),
           similar(embedding, cosine, max_rows = 10))]
#[rule(anyone)]
#[search(Chunk::label())]
#[ordering(by(id), default("id"))]
pub struct ChunkResource;

#[tokio::test]
async fn similar_answers_the_rows_the_list_shows() {
    let Some(db) = schema("zeste_vectors_similar").await else {
        return;
    };
    let app = zeste::Application::new("Vectors", "1")
        .api(zeste::api::Api::new("vectors").resource::<ChunkResource>());
    let client = zeste::testing::Client::new(&app, &db);
    let get = async |url: &str| {
        let answer = client.get(url).send().await;
        (answer.status(), answer.json())
    };
    // North-east is hidden, east itself and the row without a vector left
    // out; each with its distance.
    let (status, body) = get("/chunks/1/similar").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body,
        serde_json::json!([
            {"id": 3, "label": "north", "distance": 1.0},
            {"id": 4, "label": "west", "distance": 2.0},
        ])
    );
    // The list's search and the distance's bound apply.
    let ids = |body: serde_json::Value| -> Vec<i64> {
        body.as_array()
            .unwrap()
            .iter()
            .map(|r| r["id"].as_i64().unwrap())
            .collect()
    };
    assert_eq!(ids(get("/chunks/1/similar?search=west").await.1), [4]);
    assert_eq!(ids(get("/chunks/1/similar?max_distance=1.5").await.1), [3]);
    // A hidden row cannot be probed.
    assert_eq!(get("/chunks/2/similar").await.0, 404);
    assert_eq!(get("/chunks/1/similar?max_distance=far").await.0, 400);
}
