//! Execution on PostgreSQL. Only runs if `ZESTE_TEST_DATABASE_URL` is set;
//! each test works in its own schema.

use zeste_db::{Db, Error, FromRow, Row, get};
use zeste_query::{Model, Prefix, Query};

#[path = "postgres/dates.rs"]
mod dates;

#[derive(Debug, PartialEq)]
struct Sample {
    id: i64,
    small: i16,
    medium: i32,
    ratio: f32,
    score: Option<f64>,
    label: String,
    ok: bool,
    tags: Vec<String>,
}

impl zeste_query::Unscoped for Sample {}
impl Model for Sample {
    const TABLE: &'static str = "sample";
    const PK: &'static str = "id";
    const COLUMNS: &'static [&'static str] = &[
        "id", "small", "medium", "ratio", "score", "label", "ok", "tags",
    ];
}

impl FromRow for Sample {
    fn from_row(row: &Row, start: usize) -> Result<Self, Error> {
        Ok(Sample {
            id: get(row, start)?,
            small: get(row, start + 1)?,
            medium: get(row, start + 2)?,
            ratio: get(row, start + 3)?,
            score: get(row, start + 4)?,
            label: get(row, start + 5)?,
            ok: get(row, start + 6)?,
            tags: get(row, start + 7)?,
        })
    }
}

fn col<T>(name: &'static str) -> zeste_query::Path<T> {
    Prefix::root::<Sample>().col(name)
}

async fn db(schema: &str) -> Option<Db> {
    let url = zeste_db::testing::database_url()?;
    let db = Db::connect_fresh_schema(&url, schema)
        .await
        .expect("test schema");
    db.batch_execute(
        "CREATE TABLE sample (
             id bigint PRIMARY KEY, small smallint NOT NULL, medium integer NOT NULL,
             ratio real NOT NULL, score double precision, label text NOT NULL,
             ok boolean NOT NULL, tags varchar(10)[] NOT NULL DEFAULT '{}',
             seasons integer[] NOT NULL DEFAULT '{}', data jsonb NOT NULL DEFAULT '{}');
         INSERT INTO sample VALUES
             (1, 7, 70000, 0.5, 1.5,  'one',   true,  '{a,b}', '{1,2,3}', '{\"MAREE\": 12}'),
             (2, 8, 80000, 1.5, NULL, 'two',   false, '{}',    '{}',      '{}'),
             (3, 9, 90000, 2.5, 3.5,  'three', true,  '{c}',   '{3,4}',   '{\"FRUIT\": 1, \"MAREE\": 2}');",
    )
    .await
    .expect("test table");
    Some(db)
}

#[tokio::test]
async fn decodes_every_column_type() {
    let Some(db) = db("zeste_db_decode").await else {
        return;
    };
    let rows = db
        .all(&Query::<Sample>::new().order_by([col::<i64>("id").asc()]))
        .await
        .unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(
        rows[0],
        Sample {
            id: 1,
            small: 7,
            medium: 70000,
            ratio: 0.5,
            score: Some(1.5),
            label: "one".into(),
            ok: true,
            tags: vec!["a".into(), "b".into()],
        }
    );
    assert_eq!(rows[1].score, None);
}

#[tokio::test]
async fn integer_params_take_the_width_of_the_column() {
    // A `Value::Int` compared to a smallint, an integer, a bigint, and a
    // float value compared to a real and a double precision.
    let Some(db) = db("zeste_db_params").await else {
        return;
    };
    let q = Query::<Sample>::new()
        .filter(col::<i64>("small").ge(8))
        .filter(col::<i64>("medium").in_([80000, 90000]))
        .filter(col::<i64>("id").lt(3))
        .filter(col::<f64>("ratio").gt(1.0))
        .filter(col::<bool>("ok").eq(false))
        .filter(col::<String>("label").like("tw%"));
    let rows = db.all(&q).await.unwrap();
    assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), vec![2]);

    let q = Query::<Sample>::new().filter(col::<f64>("score").gt(2.0));
    assert_eq!(db.count(&q).await.unwrap(), 1);
}

/// The ids of the rows matching `cond`.
async fn ids(db: &Db, cond: zeste_query::Cond) -> Vec<i64> {
    let q = Query::<Sample>::new()
        .filter(cond)
        .order_by([col::<i64>("id").asc()]);
    db.all(&q).await.unwrap().iter().map(|r| r.id).collect()
}

#[tokio::test]
async fn array_and_json_operators() {
    let Some(db) = db("zeste_db_arrays").await else {
        return;
    };
    // `&&` and `@>` on a varchar[], with a text[] parameter.
    assert_eq!(
        ids(&db, col::<Vec<String>>("tags").overlaps(["b", "c"])).await,
        [1, 3]
    );
    assert_eq!(
        ids(&db, col::<Vec<String>>("tags").contains(["a", "b"])).await,
        [1]
    );
    // On an integer[]: the bigint values sent as the column's type.
    assert_eq!(
        ids(&db, col::<Vec<i32>>("seasons").overlaps([3])).await,
        [1, 3]
    );
    assert_eq!(
        ids(&db, col::<Vec<i32>>("seasons").contains([1, 3])).await,
        [1]
    );
    assert!(
        ids(&db, col::<Vec<i32>>("seasons").overlaps([9]))
            .await
            .is_empty()
    );
    // `?` and `?|` on a jsonb.
    let data = || zeste_query::JsonRoot::new(col::<zeste_query::Json>("data"));
    assert_eq!(ids(&db, data().has_key("MAREE")).await, [1, 3]);
    assert_eq!(ids(&db, data().has_any_key(["FRUIT", "VIANDE"])).await, [3]);
    assert!(
        ids(&db, data().has_any_key(Vec::<String>::new()))
            .await
            .is_empty()
    );
}

#[tokio::test]
async fn out_of_range_integer_is_never_truncated() {
    let Some(db) = db("zeste_db_range").await else {
        return;
    };
    // Compared: a `smallint` is never 100,000. No row, and no error (it
    // was one: the parameter was typed from the column, and did not fit).
    let q = Query::<Sample>::new().filter(col::<i64>("small").eq(100_000));
    assert!(db.all(&q).await.unwrap().is_empty());
    let below = Query::<Sample>::new().filter(col::<i64>("small").lt(100_000));
    assert!(!db.all(&below).await.unwrap().is_empty());
    // Written: an error of the database, the column cannot hold it.
    let written = zeste_query::Update::<Sample>::new()
        .set(col::<i64>("small"), 100_000)
        .filter(col::<i64>("id").eq(1));
    let refused = db.execute(&written).await;
    assert!(matches!(refused, Err(Error::Database(_))), "{refused:?}");
}

#[tokio::test]
async fn tuples_first_and_count() {
    let Some(db) = db("zeste_db_tuples").await else {
        return;
    };
    let q = Query::<Sample>::new().order_by([col::<i64>("id").desc()]);

    let pairs: Vec<(i64, String, Option<f64>)> = db
        .rows(
            &q.clone()
                .select((
                    col::<i64>("id"),
                    col::<String>("label"),
                    col::<f64>("score"),
                ))
                .into_select(),
        )
        .await
        .unwrap();
    assert_eq!(
        pairs,
        vec![
            (3, "three".into(), Some(3.5)),
            (2, "two".into(), None),
            (1, "one".into(), Some(1.5))
        ]
    );

    assert_eq!(db.first(&q).await.unwrap().map(|s| s.id), Some(3));
    let none = Query::<Sample>::new().filter(col::<i64>("id").gt(99));
    assert!(db.first(&none).await.unwrap().is_none());
    // Ordering and limit are left out of the count.
    assert_eq!(db.count(&q.limit(1)).await.unwrap(), 3);
}

#[tokio::test]
async fn refused_query_never_reaches_the_database() {
    let Some(db) = db("zeste_db_refused").await else {
        return;
    };
    let elsewhere = Prefix::of("other_table").col::<i64>("id");
    let err = db
        .all(&Query::<Sample>::new().filter(elsewhere.eq(1)))
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Query(_)), "{err}");
}

#[tokio::test]
async fn schema_name_is_validated() {
    assert!(matches!(
        Db::connect_with_schema("postgres://u@localhost/d", "x; DROP"),
        Err(Error::Config(_))
    ));
}

async fn labels(db: &Db) -> Vec<String> {
    let q = Query::<Sample>::new().order_by([col::<i64>("id").asc()]);
    db.all(&q)
        .await
        .unwrap()
        .into_iter()
        .map(|s| s.label)
        .collect()
}

fn rename(id: i64, label: &str) -> zeste_query::Update<Sample> {
    zeste_query::Update::<Sample>::new()
        .set(col::<String>("label"), label)
        .filter(col::<i64>("id").eq(id))
}

#[tokio::test]
async fn update_returns_the_number_of_rows() {
    let Some(db) = db("zeste_db_update").await else {
        return;
    };
    assert_eq!(db.execute(&rename(2, "deux")).await.unwrap(), 1);
    assert_eq!(db.execute(&rename(99, "none")).await.unwrap(), 0);
    let many = zeste_query::Update::<Sample>::new()
        .set(col::<bool>("ok"), false)
        .set(col::<i64>("medium"), 5)
        .filter(col::<i64>("id").ge(2));
    assert_eq!(db.execute(&many).await.unwrap(), 2);
    assert_eq!(labels(&db).await, vec!["one", "deux", "three"]);

    let n = db
        .execute_sql(
            "UPDATE sample SET label = upper(label) WHERE id = $1",
            &[zeste_query::Value::Int(1)],
        )
        .await
        .unwrap();
    assert_eq!(n, 1);
    assert_eq!(labels(&db).await[0], "ONE");
}

#[tokio::test]
async fn transaction_commit_rollback_and_drop() {
    let Some(db) = db("zeste_db_tx").await else {
        return;
    };

    // Inside the transaction the change is visible; outside, not yet.
    let tx = db.begin().await.unwrap();
    tx.db().execute(&rename(1, "first")).await.unwrap();
    assert_eq!(labels(tx.db()).await[0], "first");
    assert_eq!(labels(&db).await[0], "one");
    tx.commit().await.unwrap();
    assert_eq!(labels(&db).await[0], "first");

    let tx = db.begin().await.unwrap();
    tx.db().execute(&rename(1, "eins")).await.unwrap();
    tx.rollback().await.unwrap();
    assert_eq!(labels(&db).await[0], "first");

    // Dropped without commit (an early return, a `?`): rolled back.
    {
        let tx = db.begin().await.unwrap();
        tx.db().execute(&rename(1, "uno")).await.unwrap();
    }
    assert_eq!(labels(&db).await[0], "first");

    // The loaders and typed reads run inside a transaction too.
    let tx = db.begin().await.unwrap();
    let locked = tx
        .db()
        .first(
            &Query::<Sample>::new()
                .filter(col::<i64>("id").eq(1))
                .for_update(),
        )
        .await
        .unwrap();
    assert_eq!(locked.map(|s| s.label), Some("first".to_owned()));
    tx.commit().await.unwrap();
}

/// A transaction inside another: a savepoint, released or rolled back to,
/// dropped and rolled back to, a failure inside it rolled back alone.
#[tokio::test]
async fn a_transaction_inside_another_is_a_savepoint() {
    let Some(db) = db("zeste_db_savepoints").await else {
        return;
    };
    let outer = db.begin().await.unwrap();
    let inner = outer.db().begin().await.unwrap();
    assert!(inner.db().in_transaction());
    inner.db().execute(&rename(1, "kept")).await.unwrap();
    inner.commit().await.unwrap();
    let inner = outer.db().begin().await.unwrap();
    inner.db().execute(&rename(2, "dropped")).await.unwrap();
    inner.rollback().await.unwrap();
    {
        let inner = outer.db().begin().await.unwrap();
        inner.db().execute(&rename(2, "dropped too")).await.unwrap();
    }
    // A statement that fails inside: its savepoint rolled back to, the
    // outer transaction goes on.
    let inner = outer.db().begin().await.unwrap();
    let duplicate = "INSERT INTO sample (id, small, medium, ratio, label, ok) \
                     VALUES (1, 1, 1, 1, 'dup', true)";
    assert!(inner.db().execute_sql(duplicate, &[]).await.is_err());
    assert!(inner.commit().await.is_err());
    // Three levels.
    let inner = outer.db().begin().await.unwrap();
    let innermost = inner.db().begin().await.unwrap();
    innermost.db().execute(&rename(3, "deep")).await.unwrap();
    innermost.commit().await.unwrap();
    inner.commit().await.unwrap();
    assert_eq!(labels(outer.db()).await[..3], ["kept", "two", "deep"]);
    assert_eq!(labels(&db).await[0], "one");
    outer.commit().await.unwrap();
    assert_eq!(labels(&db).await[..3], ["kept", "two", "deep"]);
}

/// A row another transaction locked: skipped (`SKIP LOCKED`), or an
/// error at once (`NOWAIT`), where `FOR UPDATE` alone would wait.
#[tokio::test]
async fn a_locked_row_is_skipped_or_refused() {
    let Some(db) = db("zeste_db_locks").await else {
        return;
    };
    let ids = |q: Query<Sample>| {
        let db = db.clone();
        async move {
            db.all(&q)
                .await
                .map(|rows| rows.into_iter().map(|s| s.id).collect::<Vec<i64>>())
        }
    };
    let holder = db.begin().await.unwrap();
    let one = Query::<Sample>::new()
        .filter(col::<i64>("id").eq(1))
        .for_update();
    holder.db().first(&one).await.unwrap();
    let all = || Query::<Sample>::new().order_by([col::<i64>("id").asc()]);
    let other = db.begin().await.unwrap();
    let skipped: Vec<i64> = other
        .db()
        .all(&all().skip_locked())
        .await
        .unwrap()
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert!(!skipped.contains(&1) && !skipped.is_empty(), "{skipped:?}");
    let refused = other.db().all(&all().nowait()).await;
    assert!(refused.is_err(), "NOWAIT on a held row fails at once");
    other.rollback().await.unwrap();
    holder.rollback().await.unwrap();
    assert!(ids(all().nowait()).await.unwrap().contains(&1));
}

/// A test's pinned connection: one transaction, rolled back at the end;
/// `begin` a savepoint; a failed statement at the root rolled back alone.
#[tokio::test]
async fn a_pinned_connection_rolls_everything_back() {
    let Some(_) = db("zeste_db_pinned").await else {
        return;
    };
    let url = zeste_db::testing::database_url().unwrap();
    let pinned = Db::pinned(&url, "zeste_db_pinned").await.unwrap();
    assert!(pinned.is_pinned() && !pinned.in_transaction());
    assert!(pinned.pool_status().is_none());

    pinned.execute(&rename(1, "first")).await.unwrap();
    assert_eq!(labels(&pinned).await[0], "first");

    // A refused statement at the root does not abort what follows.
    let duplicate = "INSERT INTO sample (id, small, medium, ratio, label, ok) \
                     VALUES (1, 1, 1, 1, 'dup', true)";
    assert!(pinned.execute_sql(duplicate, &[]).await.is_err());
    assert_eq!(labels(&pinned).await[0], "first");

    // A transaction is a savepoint: committed, rolled back, dropped.
    let tx = pinned.begin().await.unwrap();
    assert!(tx.db().in_transaction() && tx.db().is_pinned());
    tx.db().execute(&rename(1, "second")).await.unwrap();
    // One inside it: another savepoint, its write kept with the outer's.
    let inner = tx.db().begin().await.unwrap();
    inner.db().execute(&rename(3, "drei")).await.unwrap();
    inner.rollback().await.unwrap();
    tx.commit().await.unwrap();
    assert_eq!(labels(&pinned).await[0], "second");
    assert_eq!(labels(&pinned).await[2], "three");

    let tx = pinned.begin().await.unwrap();
    tx.db().execute(&rename(1, "eins")).await.unwrap();
    tx.rollback().await.unwrap();
    assert_eq!(labels(&pinned).await[0], "second");

    {
        let tx = pinned.begin().await.unwrap();
        tx.db().execute(&rename(1, "uno")).await.unwrap();
        // A failed statement inside: the transaction is aborted, as on a
        // pool, until it is rolled back (here, dropped).
        assert!(tx.db().execute_sql(duplicate, &[]).await.is_err());
        assert!(tx.db().execute(&rename(2, "x")).await.is_err());
    }
    assert_eq!(labels(&pinned).await, ["second", "two", "three"]);

    // Two savepoints finished out of order: the outer one waits for the
    // inner one.
    let outer = pinned.begin().await.unwrap();
    outer.db().execute(&rename(2, "deux")).await.unwrap();
    let inner = pinned.begin().await.unwrap();
    inner.db().execute(&rename(3, "trois")).await.unwrap();
    outer.commit().await.unwrap();
    inner.rollback().await.unwrap();
    assert_eq!(labels(&pinned).await, ["second", "deux", "three"]);

    // Nothing was committed: another connection sees the rows as they were.
    assert_eq!(
        labels(&Db::connect_with_schema(&url, "zeste_db_pinned").unwrap()).await[0],
        "one"
    );
    drop(pinned);
    let again = Db::pinned(&url, "zeste_db_pinned").await.unwrap();
    assert_eq!(labels(&again).await, ["one", "two", "three"]);
}

/// `make`'s retype of a polygon column to a multipolygon, run on rows that
/// hold polygons: PostGIS refuses a cast, `ST_Multi` converts them.
#[tokio::test]
async fn a_polygon_column_becomes_a_multipolygon_one() {
    use zeste_db::migrations::Operation;
    let Some(db) = db("zeste_db_retype").await else {
        return;
    };
    let available: Vec<(i64,)> = db
        .query_sql(
            "SELECT count(*) FROM pg_available_extensions WHERE name = 'postgis'",
            &[],
        )
        .await
        .unwrap();
    if available[0].0 < 1 {
        eprintln!("no PostGIS on this server: skipped");
        return;
    }
    db.batch_execute(
        "SELECT pg_advisory_xact_lock(7226392130127071);
         CREATE EXTENSION IF NOT EXISTS postgis WITH SCHEMA public;
         CREATE TABLE commune (id bigint PRIMARY KEY, shape geography(Polygon,4326));
         INSERT INTO commune VALUES
             (1, 'SRID=4326;POLYGON((0 0, 1 0, 1 1, 0 1, 0 0))'), (2, NULL);",
    )
    .await
    .unwrap();
    let retype = Operation::AlterType {
        table: "commune".into(),
        column: "shape".into(),
        from: "geography(Polygon,4326)".into(),
        sql_type: "geography(MultiPolygon,4326)".into(),
    };
    db.batch_execute(&retype.sql())
        .await
        .expect("the rows convert");
    let shapes: Vec<(i64, Option<String>)> = db
        .query_sql(
            "SELECT id, GeometryType(shape::geometry) FROM commune ORDER BY id",
            &[],
        )
        .await
        .unwrap();
    assert_eq!(shapes, [(1, Some("MULTIPOLYGON".to_owned())), (2, None)]);
}

/// A connection PostgreSQL refuses says why in its own words, not the
/// driver's "db error" alone.
#[tokio::test]
async fn a_connection_refused_says_why() {
    let Some(url) = zeste_db::testing::database_url() else {
        return;
    };
    let (server, _) = url.rsplit_once('/').expect("a database's address");
    let db = Db::connect(&format!("{server}/zeste_nowhere")).unwrap();
    let refused = db.batch_execute("SELECT 1").await.unwrap_err().to_string();
    assert!(refused.starts_with("connection pool: "), "{refused}");
    assert!(
        refused.contains("database \"zeste_nowhere\" does not exist"),
        "{refused}"
    );
}
