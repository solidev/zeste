//! Geographic columns: a GiST index by default on each, unless the field
//! says `spatial_index = false` or the model indexes it itself; a geography
//! against another: `intersects`, `within`, `contains`, with a column, a
//! shape given as a value, a box, a point. On PostGIS where the server has
//! it.

use zeste::db::geo::{BBox, Point, Polygon};
use zeste::prelude::*;
use zeste::query::{IndexDef, Schema};

/// Parks and the places in them.
#[derive(Debug, Clone, PartialEq, Model)]
#[model(table = "spatial_park")]
pub struct Park {
    pub id: ParkId,
    #[column(max_length = 50)]
    pub name: String,
    /// Indexed by default.
    #[column(sql = "geography(Polygon,4326)")]
    pub outline: Polygon,
    /// Not indexed: said so.
    #[column(sql = "geography(Point,4326)", spatial_index = false)]
    pub gate: Option<Point>,
}

/// A place, its position indexed by the model under a name of its own.
#[derive(Debug, Clone, PartialEq, Model)]
#[model(table = "spatial_place")]
#[index(gist(position), name = "spatial_place_where")]
pub struct Place {
    pub id: i64,
    #[column(max_length = 50)]
    pub name: String,
    #[column(sql = "geography(Point,4326)")]
    pub position: Point,
    #[fk(Park, on_delete = cascade)]
    pub park_id: Option<ParkId>,
}

fn gist(indexes: &[IndexDef]) -> Vec<(Option<&str>, Option<&str>)> {
    indexes.iter().map(|i| (i.name, i.sql)).collect()
}

#[test]
fn a_gist_index_by_default() {
    assert_eq!(
        gist(Park::INDEXES),
        [(None, Some("USING gist (\"outline\")"))]
    );
    assert_eq!(
        gist(Place::INDEXES),
        [(
            Some("spatial_place_where"),
            Some("USING gist (\"position\")")
        )]
    );
    let ddl = zeste::schema::ddl(&[zeste::schema::Table::of::<Park>()]);
    assert!(
        ddl.contains(
            r#"CREATE INDEX "spatial_park_outline_idx" ON "spatial_park" USING gist ("outline")"#
        ),
        "{ddl}"
    );
}

/// A square of `side` degrees whose south-west corner is `(lng, lat)`.
fn square(lng: f64, lat: f64, side: f64) -> Polygon {
    let (e, n) = (lng + side, lat + side);
    Polygon(vec![vec![
        [lng, lat],
        [e, lat],
        [e, n],
        [lng, n],
        [lng, lat],
    ]])
}

async fn parks(schema: &str) -> Option<Db> {
    let url = zeste::db::testing::database_url()?;
    let db = Db::connect_fresh_schema(&url, schema)
        .await
        .expect("a schema");
    db.batch_execute(
        "SELECT pg_advisory_xact_lock(7226392130127071);
         CREATE EXTENSION IF NOT EXISTS postgis WITH SCHEMA public;",
    )
    .await
    .unwrap();
    let tables = [
        zeste::schema::Table::of::<Park>(),
        zeste::schema::Table::of::<Place>(),
    ];
    db.batch_execute(&zeste::schema::ddl(&tables))
        .await
        .unwrap();
    db.batch_execute(
        "INSERT INTO spatial_park (id, name, outline) VALUES
           (1, 'big', 'SRID=4326;POLYGON((2 48,3 48,3 49,2 49,2 48))'),
           (2, 'small', 'SRID=4326;POLYGON((2.2 48.2,2.3 48.2,2.3 48.3,2.2 48.3,2.2 48.2))');
         INSERT INTO spatial_place (id, name, position) VALUES
           (1, 'in both', 'SRID=4326;POINT(2.25 48.25)'),
           (2, 'in big', 'SRID=4326;POINT(2.8 48.8)'),
           (3, 'out', 'SRID=4326;POINT(5 45)');",
    )
    .await
    .unwrap();
    Some(db)
}

async fn names<M: Model + FromRow>(db: &Db, query: Query<M>, name: fn(M) -> String) -> Vec<String> {
    db.all(&query)
        .await
        .unwrap()
        .into_iter()
        .map(name)
        .collect()
}

#[tokio::test]
async fn a_geography_against_another() {
    let Some(db) = parks("zeste_spatial_values").await else {
        return;
    };
    let place = |p: Place| p.name;
    let park = |p: Park| p.name;
    let by_id = |q: Query<Place>| q.order_by([Place::id().asc()]);
    // A shape given as a value: a client's polygon.
    let q = Query::<Place>::new().filter(Place::position().within(square(2.0, 48.0, 0.5)));
    assert_eq!(names(&db, by_id(q), place).await, ["in both"]);
    // A box: a map's view.
    let view = BBox::parse("2.0,48.0,3.0,49.0").unwrap();
    let q = Query::<Place>::new().filter(Place::position().intersects(view));
    assert_eq!(names(&db, by_id(q), place).await, ["in both", "in big"]);
    // A point, and another shape.
    let q = Query::<Park>::new()
        .filter(Park::outline().contains(Point {
            lng: 2.25,
            lat: 48.25,
        }))
        .order_by([Park::id().asc()]);
    assert_eq!(names(&db, q, park).await, ["big", "small"]);
    let q = Query::<Park>::new().filter(Park::outline().within(square(2.1, 48.1, 0.3)));
    assert_eq!(names(&db, q, park).await, ["small"]);
    let q = Query::<Park>::new()
        .filter(Park::outline().intersects(square(2.9, 48.9, 1.0)))
        .order_by([Park::id().asc()]);
    assert_eq!(names(&db, q, park).await, ["big"]);
}

#[tokio::test]
async fn a_column_against_another() {
    let Some(db) = parks("zeste_spatial_columns").await else {
        return;
    };
    // The places a park holds: a sub-query on the other column.
    let small = Query::<Park>::new().filter(Park::name().eq("small"));
    let outline = db.all(&small).await.unwrap().remove(0).outline;
    let q = Query::<Place>::new().filter(Place::position().within(outline));
    assert_eq!(names(&db, q, |p: Place| p.name).await, ["in both"]);
    // Through a relation: a place in its own park.
    db.batch_execute("UPDATE spatial_place SET park_id = 2 WHERE id IN (1, 2)")
        .await
        .unwrap();
    let q = Query::<Place>::new().filter(Place::position().within(Place::park().outline()));
    assert_eq!(names(&db, q, |p: Place| p.name).await, ["in both"]);
}
