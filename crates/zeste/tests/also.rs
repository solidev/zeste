//! `Query::also`: a model and values computed beside it, in one query.
#![cfg(feature = "testing")]

use zeste::db::Db;
use zeste::prelude::*;
use zeste::query::func;

#[derive(Debug, Clone, PartialEq, Model)]
#[model(table = "also_town")]
pub struct Town {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Model)]
#[model(table = "also_shop")]
pub struct Shop {
    pub id: i64,
    pub name: String,
    #[fk(Town)]
    pub town_id: Option<i64>,
    pub visits: i32,
}

async fn schema(name: &str) -> Option<Db> {
    let app = zeste::Application::new("Also", "1");
    let db = zeste::testing::fresh_schema(&app, name).await?;
    db.batch_execute(
        "CREATE TABLE also_town (id bigint PRIMARY KEY, name text NOT NULL);
         CREATE TABLE also_shop (id bigint PRIMARY KEY, name text NOT NULL,
             town_id bigint REFERENCES also_town, visits integer NOT NULL);
         INSERT INTO also_town VALUES (1, 'Rennes');
         INSERT INTO also_shop VALUES (1, 'a', 1, 5), (2, 'b', NULL, 7), (3, 'c', 1, 1);",
    )
    .await
    .unwrap();
    Some(db)
}

fn shops() -> Query<Shop> {
    Query::<Shop>::new().order_by([Shop::id().asc()])
}

#[tokio::test]
async fn a_value_a_tuple_a_null() {
    let Some(db) = schema("zeste_also").await else {
        return;
    };
    let models = db.all(&shops()).await.unwrap();
    // One value, its type said by the query.
    let rows = db.rows(&shops().also(Shop::name().upper())).await.unwrap();
    let upper: Vec<&str> = rows.iter().map(|(_, name)| name.as_str()).collect();
    assert_eq!(upper, ["A", "B", "C"]);
    let read: Vec<Shop> = rows.iter().map(|(shop, _)| shop.clone()).collect();
    assert_eq!(read, models);
    // A related column, null without a town.
    let rows: Vec<(Shop, Option<String>)> =
        db.rows(&shops().also(Shop::town().name())).await.unwrap();
    let towns: Vec<Option<&str>> = rows.iter().map(|(_, town)| town.as_deref()).collect();
    assert_eq!(towns, [Some("Rennes"), None, Some("Rennes")]);
    // A tuple; a tuple of one is its value.
    let both = (Shop::town().name(), func::int(3));
    let rows: Vec<(Shop, (Option<String>, i64))> = db.rows(&shops().also(both)).await.unwrap();
    assert_eq!(rows[1], (models[1].clone(), (None, 3)));
    let rows: Vec<(Shop, i32)> = db.rows(&shops().also((Shop::visits(),))).await.unwrap();
    assert_eq!(rows[2].1, 1);
}

/// It is a query still: filtered, ordered, cut and counted after.
#[tokio::test]
async fn a_query_still() {
    let Some(db) = schema("zeste_also_still").await else {
        return;
    };
    let query = Query::<Shop>::new()
        .also(Shop::visits())
        .filter(Shop::visits().ge(2))
        .order_by([Shop::visits().desc()]);
    assert_eq!(db.count(&query).await.unwrap(), 2);
    let rows = db.rows(&query.clone().limit(1)).await.unwrap();
    assert_eq!((rows.len(), rows[0].0.id, rows[0].1), (1, 2, 7));
    // Found first, then ordered.
    let found = db
        .rows(&query.clone().limit(1).found_first())
        .await
        .unwrap();
    assert_eq!(found, rows);
    // As they come.
    let mut stream = db.stream_rows(&query);
    let mut visits = Vec::new();
    while let Some((shop, n)) = stream.next().await.unwrap() {
        assert_eq!(shop.visits, n);
        visits.push(n);
    }
    assert_eq!(visits, [7, 5]);
}
