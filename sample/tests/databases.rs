//! Which server a request works on: the primary, a replica, another
//! database. On PostgreSQL (see `common/mod.rs` for the environment variable).
//!
//! The test server has no replica: the "replica" here is a second handle on
//! the same server, which is therefore never late. What a late replica
//! changes is tested with a position the server has not reached; the real
//! thing needs a server that streams to another.

mod common;

use zeste::testing::Test;

use sample::network::{Station, StationId};
use zeste::Model;
use zeste::api::{Databases, Incoming};
use zeste::db::Error;
use zeste::prelude::*;

/// A model of another database.
#[derive(Debug, Clone, Model)]
#[model(table = "network_station", database = "stats")]
#[allow(dead_code)]
struct StationStat {
    id: i64,
}

/// A database a model names and the application was not given is said
/// when the application starts, with its tables. No server is needed:
/// nothing connects.
#[test]
fn a_database_no_one_gave_is_reported() {
    let db = Db::connect("postgres://nobody@127.0.0.1:1/none").unwrap();
    let tables = [
        zeste::schema::Table::of::<Station>(),
        zeste::schema::Table::of::<StationStat>(),
    ];

    let missing = Databases::new(db.clone()).missing(&tables);
    assert_eq!(missing.len(), 1, "{missing:?}");
    assert!(missing[0].contains("`stats`"), "{missing:?}");
    assert!(missing[0].contains("network_station"), "{missing:?}");
    assert!(missing[0].contains("given: default"), "{missing:?}");

    let both = Databases::new(db.clone()).with("stats", Cluster::new(db));
    assert!(both.missing(&tables).is_empty());
}

fn again(schema: &str) -> Db {
    let url = std::env::var("ZESTE_TEST_DATABASE_URL").unwrap();
    Db::connect_with_schema(&url, schema).unwrap()
}

fn request<'a>(token: Option<&'a str>, writes: bool, position: Option<&'a str>) -> Incoming<'a> {
    Incoming {
        authorization: token,
        writes,
        position,
        target: None,
    }
}

const ROOT: Option<&str> = Some("Bearer root-token");

#[zeste::test(schema, seed = "../seed.sql")]
async fn reads_go_to_a_replica_that_has_caught_up(t: Test) {
    let db = t.db.clone();
    let cluster = Cluster::new(db.clone()).replica(again(t.schema().expect("a schema of its own")));
    let state = sample::bare_app().state_with(Databases::of(cluster.clone()));

    // A request that only reads works on the replica, which refuses a
    // write before it reaches the server.
    let reading = state.enter(request(None, false, None)).await.unwrap();
    assert!(reading.db.is_read_only());
    assert_eq!(reading.db.count(&Query::<Station>::new()).await.unwrap(), 6);
    let renamed = Update::<Station>::new()
        .set(Station::name(), "x".to_owned())
        .filter(Station::id().eq(StationId::new(1)));
    assert!(matches!(
        reading.db.execute(&renamed).await,
        Err(Error::ReadOnly(_))
    ));
    // It can still ask for the primary, for the read that cannot be late.
    assert!(!reading.primary().unwrap().is_read_only());

    // A request that writes works on the primary, and leaves a position.
    let writing = state.enter(request(ROOT, true, None)).await.unwrap();
    assert!(!writing.db.is_read_only());
    writing.db.execute(&renamed).await.unwrap();
    let position = state.written(&writing).await.expect("a position");
    assert_eq!(Position::parse(&position.to_string()), Some(position));

    // The same user reads next: the replica has that position (it is the
    // same server), so the read goes there.
    let next = state.enter(request(ROOT, false, None)).await.unwrap();
    assert!(next.db.is_read_only());

    // A position the replica has not reached, sent back by a client or
    // remembered for the user: the read goes to the primary.
    let ahead = "FFFFFF/0";
    let late = state
        .enter(request(None, false, Some(ahead)))
        .await
        .unwrap();
    assert!(!late.db.is_read_only());
    assert!(!cluster.reader(Position::parse(ahead)).await.is_read_only());
    assert!(cluster.reader(Some(position)).await.is_read_only());
    // Something that is not a position is no position.
    let odd = state
        .enter(request(None, false, Some("1; DROP TABLE x")))
        .await
        .unwrap();
    assert!(odd.db.is_read_only());

    // Without a replica nothing can be late: no position, no extra query.
    let alone = sample::bare_app().state(db);
    let writing = alone.enter(request(ROOT, true, None)).await.unwrap();
    assert_eq!(alone.written(&writing).await, None);
    let reading = alone.enter(request(None, false, None)).await.unwrap();
    assert!(!reading.db.is_read_only());
}

#[zeste::test(schema, seed = "../seed.sql")]
async fn a_model_is_only_queried_on_its_database(t: Test) {
    let db = t.db.clone();
    let stats = Cluster::new(again(t.schema().expect("a schema of its own"))).read_only();
    let databases = Databases::new(db).with("stats", stats);
    let state = sample::bare_app().state_with(databases);
    let ctx = state.enter(request(ROOT, true, None)).await.unwrap();

    assert_eq!(<StationStat as Model>::DATABASE, "stats");
    // On the default database, a model of another one is refused before
    // any SQL is sent.
    let Err(Error::WrongDatabase {
        expected, actual, ..
    }) = ctx.db.all(&Query::<StationStat>::new()).await
    else {
        panic!("expected a refusal");
    };
    assert_eq!((expected, actual.as_str()), ("stats", "default"));

    // On its own database it is read; that one is never written, even by
    // a request that writes.
    let other = ctx.database("stats").await.unwrap();
    assert_eq!(other.database(), "stats");
    assert_eq!(
        other.all(&Query::<StationStat>::new()).await.unwrap().len(),
        6
    );
    let emptied = Delete::<StationStat>::new().filter(StationStat::id().eq(1));
    assert!(matches!(
        other.delete(&emptied).await,
        Err(Error::ReadOnly(_))
    ));
    // And the default database's models are not read there.
    assert!(matches!(
        other.count(&Query::<Station>::new()).await,
        Err(Error::WrongDatabase { .. })
    ));
    assert!(ctx.database("nowhere").await.is_err());
}

/// Over HTTP: a write answers with the position, a read does not.
#[cfg(feature = "axum")]
#[zeste::test(schema, seed = "../seed.sql")]
async fn a_write_answers_with_its_position(t: Test) {
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;
    use zeste::api::POSITION_HEADER;

    let db = t.db.clone();
    let cluster = Cluster::new(db).replica(again(t.schema().expect("a schema of its own")));
    // The application's state: a deletion follows what points to the row.
    let state = sample::app().state_with(Databases::of(cluster));
    let send = |method: &'static str, uri: &'static str, body: &'static str| {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header("Authorization", "Bearer root-token")
            .body(Body::from(body))
            .unwrap();
        let router = sample::app().router(state.clone());
        async move { router.oneshot(request).await.unwrap() }
    };

    let created = send(
        "POST",
        "/stations",
        r#"{"code": "NTE", "name": "Nantes", "city": "Nantes", "region": 1}"#,
    )
    .await;
    assert_eq!(created.status().as_u16(), 201);
    let position = created.headers().get(POSITION_HEADER).expect("a position");
    assert!(Position::parse(position.to_str().unwrap()).is_some());
    let patched = send("PATCH", "/stations/1", r#"{"name": "A"}"#).await;
    assert!(patched.headers().contains_key(POSITION_HEADER));
    let deleted = send("DELETE", "/stations/4?confirm=yes", "").await;
    assert_eq!(deleted.status().as_u16(), 200);
    assert!(deleted.headers().contains_key(POSITION_HEADER));
    let read = send("GET", "/stations", "").await;
    assert_eq!(read.status().as_u16(), 200);
    assert!(!read.headers().contains_key(POSITION_HEADER));
}

/// Another database's replica is read without waiting for the position the
/// client sent: that position is the default database's.
#[zeste::test(schema, seed = "../seed.sql")]
async fn another_database_reads_its_replica_whatever_the_position(t: Test) {
    let db = t.db.clone();
    let stats = Cluster::new(again(t.schema().expect("a schema of its own")))
        .replica(again(t.schema().expect("a schema of its own")));
    let databases = Databases::new(db).with("stats", stats);
    let state = sample::bare_app().state_with(databases);
    // A position no server has reached: the default database's primary,
    // the other's replica.
    let reading = state
        .enter(request(None, false, Some("FFFF/FFFFFFFF")))
        .await
        .unwrap();
    assert!(!reading.db.is_read_only());
    let other = reading.database("stats").await.unwrap();
    assert!(other.is_read_only());
}
