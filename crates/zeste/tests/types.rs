//! The column types beyond `Value`'s own (a typed JSON among them), written and read back on
//! PostgreSQL: by an insert, an update, and an input read from JSON. The
//! PostGIS and pgvector ones only where the server has those extensions.
//!
//! Runs when `ZESTE_TEST_DATABASE_URL` is set, with the feature `decimal`.
#![cfg(feature = "decimal")]

use std::net::IpAddr;

use serde_json::json;
use zeste::Input;
use zeste::db::geo::{Geometry, Point, Shape};
use zeste::db::jiff::civil::DateTime;
use zeste::db::types::{Bytes, Decimal, EnumValue, Inet, Lexeme, TsVector, Vector};
use zeste::prelude::*;

/// What a typed JSON column holds.
#[zeste::json]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stats {
    pub lines: i64,
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Model)]
#[model(table = "kinds")]
pub struct Kinds {
    pub id: i64,
    pub hash: Bytes,
    #[column(sql = "inet")]
    pub ip: Option<Inet>,
    #[column(sql = "inet[]")]
    pub ips: Vec<Inet>,
    #[column(sql = "numeric(14,3)")]
    pub amount: Option<Decimal>,
    pub data: Json,
    /// A typed JSON column.
    pub stats: Json<Stats>,
    pub at: Option<DateTime>,
    #[column(sql = "mood")]
    pub mood: EnumValue,
    #[column(sql = "tsvector")]
    pub words: Option<TsVector>,
}

#[derive(Debug, Input)]
#[input(model = Kinds)]
pub struct KindsIn {
    pub hash: Option<Bytes>,
    pub ip: Option<Inet>,
    pub ips: Option<Vec<Inet>>,
    pub amount: Option<Decimal>,
    pub data: Option<Json>,
    pub stats: Option<Json<Stats>>,
    pub at: Option<DateTime>,
    pub mood: Option<EnumValue>,
    pub words: Option<TsVector>,
}

#[derive(Debug, Clone, PartialEq, Model)]
#[model(table = "shapes")]
pub struct Shapes {
    pub id: i64,
    #[column(sql = "geography(Point,4326)")]
    pub position: Option<Point>,
    #[column(sql = "geography(Polygon,4326)")]
    pub zone: Option<Shape>,
    #[column(sql = "vector(3)")]
    pub embedding: Option<Vector>,
}

async fn schema(name: &str) -> Option<Db> {
    let url = zeste::db::testing::database_url()?;
    Some(
        Db::connect_fresh_schema(&url, name)
            .await
            .expect("a schema"),
    )
}

fn ip(text: &str) -> Inet {
    Inet(text.parse::<IpAddr>().unwrap())
}

fn words() -> TsVector {
    TsVector(vec![
        Lexeme {
            word: "gare".into(),
            positions: vec![1, 4],
        },
        Lexeme {
            word: "quai".into(),
            positions: vec![2],
        },
    ])
}

#[tokio::test]
async fn written_and_read_back() {
    let Some(db) = schema("zeste_types").await else {
        return;
    };
    db.batch_execute("CREATE TYPE mood AS ENUM ('ok', 'tired');")
        .await
        .unwrap();
    db.batch_execute(&zeste::schema::ddl(&[zeste::schema::Table::of::<Kinds>()]))
        .await
        .unwrap();

    // An insert.
    let written = db
        .insert(
            &Insert::<Kinds>::new()
                .value(Kinds::hash(), Bytes(vec![0, 1, 255]))
                .value(Kinds::ip(), ip("192.168.1.7"))
                .value(Kinds::ips(), vec![ip("10.0.0.1"), ip("2001:db8::1")])
                .value(Kinds::amount(), "1234.567".parse::<Decimal>().unwrap())
                .value(Kinds::data(), json!({"a": [1, 2], "b": null}))
                .value(
                    Kinds::stats(),
                    Json(Stats {
                        lines: 3,
                        kind: "a".into(),
                    }),
                )
                .value(Kinds::at(), jiff::civil::date(2026, 11, 16).at(9, 30, 0, 0))
                .value(Kinds::mood(), EnumValue("ok".into()))
                .value(Kinds::words(), words()),
        )
        .await
        .expect("insert");
    let read = db.first(&Query::<Kinds>::new()).await.unwrap().unwrap();
    assert_eq!(read, written);
    assert_eq!(*read.hash, [0, 1, 255]);
    assert_eq!(serde_json::to_value(&read.hash).unwrap(), json!("AAH/"));
    assert_eq!(read.ips, [ip("10.0.0.1"), ip("2001:db8::1")]);
    assert_eq!(read.amount.unwrap().to_string(), "1234.567");
    assert_eq!(read.words, Some(words()));
    assert_eq!((read.stats.lines, read.stats.kind.as_str()), (3, "a"));
    // Its keys, filtered on and selected.
    let found = db
        .all(
            &Query::<Kinds>::new()
                .filter(Kinds::stats().lines().gt(2) & Kinds::stats().kind().eq("a")),
        )
        .await
        .unwrap();
    assert_eq!(found.len(), 1);
    let picked: Vec<(i64, Json<Stats>)> = db
        .rows(&Query::<Kinds>::new().select((Kinds::stats().lines(), Kinds::stats())))
        .await
        .unwrap();
    assert_eq!((picked[0].0, picked[0].1.kind.as_str()), (3, "a"));

    // An update, and a condition on the new types.
    let changed = db
        .execute(
            &Update::<Kinds>::new()
                .set(Kinds::mood(), EnumValue("tired".into()))
                .set(Kinds::ip(), None::<Inet>)
                .filter(Kinds::hash().eq(Bytes::from(&[0u8, 1, 255][..])))
                .filter(Kinds::hash().length().eq(3)),
        )
        .await
        .unwrap();
    assert_eq!(changed, 1);
    let read = db.first(&Query::<Kinds>::new()).await.unwrap().unwrap();
    assert_eq!((read.mood.0.as_str(), read.ip), ("tired", None));

    // An input, from JSON.
    let body = json!({
        "hash": "Bwg=",
        "ip": "::1",
        "ips": ["127.0.0.1"],
        "amount": "-0.500",
        "data": [true],
        "stats": {"lines": 2, "kind": ""},
        "at": "2026-01-02T03:04:05",
        "mood": "ok",
        "words": [{"word": "train", "positions": [1]}],
    });
    let input = KindsIn::parse(&body, false).expect("valid");
    let created = db.insert(&input.insert()).await.expect("insert");
    assert_eq!(*created.hash, [7, 8]);
    assert_eq!(created.ip, Some(ip("::1")));
    assert_eq!(created.amount.unwrap().to_string(), "-0.500");
    assert_eq!(*created.data, json!([true]));
    assert_eq!(created.stats.lines, 2);
    assert_eq!(created.words.unwrap().0[0].word, "train");
    // And out again, as the JSON it came from.
    assert_eq!(
        serde_json::to_value(created.ips).unwrap(),
        json!(["127.0.0.1"])
    );
}

#[tokio::test]
async fn shapes_and_vectors() {
    let Some(db) = schema("zeste_types_shapes").await else {
        return;
    };
    let available: Vec<(i64,)> = db
        .query_sql(
            "SELECT count(*) FROM pg_available_extensions WHERE name IN ('postgis', 'vector')",
            &[],
        )
        .await
        .unwrap();
    if available[0].0 < 2 {
        eprintln!("no PostGIS or pgvector on this server: skipped");
        return;
    }
    db.batch_execute(
        "SELECT pg_advisory_xact_lock(7226392130127071);
         CREATE EXTENSION IF NOT EXISTS postgis WITH SCHEMA public;
         CREATE EXTENSION IF NOT EXISTS vector WITH SCHEMA public;",
    )
    .await
    .unwrap();
    db.batch_execute(&zeste::schema::ddl(&[zeste::schema::Table::of::<Shapes>()]))
        .await
        .unwrap();
    // A square, as PostGIS writes it: read once from SQL, written back.
    let (zone,): (Shape,) = db
        .query_sql(
            "SELECT 'SRID=4326;POLYGON((0 0,0 1,1 1,1 0,0 0))'::geography",
            &[],
        )
        .await
        .unwrap()
        .remove(0);
    let written = db
        .insert(
            &Insert::<Shapes>::new()
                .value(
                    Shapes::position(),
                    Point {
                        lng: 2.35,
                        lat: 48.85,
                    },
                )
                .value(Shapes::zone(), zone.clone())
                .value(Shapes::embedding(), Vector(vec![0.5, -1.0, 2.25])),
        )
        .await
        .expect("insert");
    let read = db.first(&Query::<Shapes>::new()).await.unwrap().unwrap();
    assert_eq!(read, written);
    assert_eq!(
        read.position,
        Some(Point {
            lng: 2.35,
            lat: 48.85
        })
    );
    assert_eq!(read.zone, Some(zone));
    let (text,): (String,) = db
        .query_sql("SELECT ST_AsText(zone) FROM shapes", &[])
        .await
        .unwrap()
        .remove(0);
    assert_eq!(text, "POLYGON((0 0,0 1,1 1,1 0,0 0))");
}

/// A place's zone and position, PostGIS only.
#[derive(Debug, Clone, PartialEq, Model)]
#[model(table = "zones")]
pub struct Zone {
    pub id: i64,
    #[column(sql = "geography(Point,4326)")]
    pub position: Option<Point>,
    #[column(sql = "geography(MultiPolygon,4326)")]
    pub area: Shape,
}

/// A multipolygon and a point read as any geometry, by a row and by a
/// select: `as_geometry()`, the same SQL.
#[tokio::test]
async fn a_geography_read_as_any_geometry() {
    let Some(db) = schema("zeste_types_widened").await else {
        return;
    };
    db.batch_execute(
        "SELECT pg_advisory_xact_lock(7226392130127071);
         CREATE EXTENSION IF NOT EXISTS postgis WITH SCHEMA public;",
    )
    .await
    .unwrap();
    db.batch_execute(&zeste::schema::ddl(&[zeste::schema::Table::of::<Zone>()]))
        .await
        .unwrap();
    db.batch_execute(
        "INSERT INTO zones (id, position, area) VALUES (1, 'SRID=4326;POINT(2.35 48.85)',
         'SRID=4326;MULTIPOLYGON(((0 0,0 1,1 1,1 0,0 0)))')",
    )
    .await
    .unwrap();
    #[derive(Debug, zeste::Row)]
    #[row(of = Zone)]
    struct Widened {
        #[row(expr = Zone::area().as_geometry())]
        area: Geometry,
    }
    let widened = db
        .rows(&Query::<Zone>::new().select(Widened::columns()))
        .await
        .unwrap();
    let square = vec![[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    assert_eq!(widened[0].area, Geometry::MultiPolygon(vec![vec![square]]));
    let (point,): (Option<Geometry>,) = db
        .rows(&Query::<Zone>::new().select((Zone::position().as_geometry(),)))
        .await
        .unwrap()
        .remove(0);
    assert_eq!(point, Some(Geometry::Point([2.35, 48.85])));
}
