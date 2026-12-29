//! Exports sent as their rows come (CSV): 25,000 rows beyond the list's
//! most, in several pieces, the same bytes as an export written whole, a
//! nested field's loader run per batch, the application's cap; xlsx still
//! capped. On PostgreSQL.
#![cfg(all(feature = "testing", feature = "xlsx"))]

use zeste::api::ApiError;
use zeste::prelude::*;
use zeste::testing::Client;
use zeste::{Application, FilterSet, Resource, Serializer};

#[derive(Debug, Clone, Model)]
#[model(table = "exs_city")]
pub struct City {
    pub id: CityId,
    pub name: String,
}

#[derive(Debug, Clone, Model)]
#[model(table = "exs_row")]
pub struct Line {
    pub id: LineId,
    pub n: i32,
    pub label: String,
    #[fk(City, on_delete = restrict)]
    pub city_id: CityId,
}

#[derive(Debug, Clone, Serializer)]
#[serializer(model = City)]
pub struct CityOut {
    pub id: Option<CityId>,
    pub name: Option<String>,
}

#[zeste::serializer(model = Line, fields = all)]
pub struct LineOut {
    #[nested(key = city_id)]
    pub city_details: Option<CityOut>,
}

#[derive(Debug, Default, FilterSet)]
#[filterset(model = Line)]
pub struct LineFilters {
    #[filter(path = Line::n(), lookup = gt)]
    pub n_above: Option<i32>,
    #[filter(path = Line::n(), lookup = le)]
    pub n_upto: Option<i32>,
}

/// The lines: an export written whole holds a page at most.
#[derive(Resource)]
#[resource(model = Line, path = "lines", out = LineOut, filters = LineFilters, max_page_size = 1000)]
#[rule(anyone)]
#[ordering(by(id, n), default("-n"))]
pub struct Lines;

fn app() -> Application {
    Application::new("Exports", "1")
        .api(zeste::api::Api::new("exs").resource::<Lines>())
        .with(zeste::api::export::Csv::new())
        .with(zeste::export::Xlsx::new())
}

async fn lines(schema: &str, rows: i32) -> Option<(Application, Db)> {
    let app = app();
    let db = zeste::testing::fresh_schema(&app, schema).await?;
    db.batch_execute(&zeste::schema::ddl(&[
        zeste::schema::Table::of::<City>(),
        zeste::schema::Table::of::<Line>(),
    ]))
    .await
    .ok()?;
    db.batch_execute(&format!(
        "INSERT INTO exs_city (id, name) VALUES (1, 'Brest'), (2, 'Paris, \"rive gauche\"');
         INSERT INTO exs_row (id, n, label, city_id)
         SELECT i, i, 'line ' || i, 1 + i % 2 FROM generate_series(1, {rows}) AS i"
    ))
    .await
    .ok()?;
    Some((app, db))
}

#[tokio::test]
async fn a_csv_of_25000_rows_is_streamed() -> Result<(), ApiError> {
    let Some((app, db)) = lines("exports_streamed_large", 25_000).await else {
        return Ok(());
    };
    let client = Client::new(&app, &db);
    let answer = client.get("/lines?format=csv").send().await;
    answer.assert_status(200);
    assert!(answer.is_streamed());
    // 25 batches of 1,000 and the end: more than one piece.
    assert!(answer.chunks().len() > 1, "{}", answer.chunks().len());
    let text = answer.text();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 25_001);
    assert_eq!(lines[0], "id,city_details,n,label,city");
    // The list's order (`-n`), a nested field loaded per batch.
    assert!(lines[1].ends_with(",25000,line 25000,1"), "{}", lines[1]);
    assert!(lines[1].contains("Brest"), "{}", lines[1]);
    assert!(lines[25_000].ends_with(",1,line 1,2"), "{}", lines[25_000]);
    assert!(lines[25_000].contains("rive gauche"), "{}", lines[25_000]);
    // xlsx is written whole: capped by the list's most rows.
    let xlsx = client.get("/lines?format=xlsx").send().await;
    xlsx.assert_status(400);
    assert!(!xlsx.is_streamed());
    // The application's cap, counted first.
    let capped = Client::new(&app.clone().export_max_rows(10_000), &db);
    let answer = capped.get("/lines?format=csv&n_above=0").send().await;
    answer.assert_status(400);
    assert_eq!(
        answer.json()["detail"],
        "25000 rows: more than an export answers (10000). Filter it."
    );
    let answer = capped.get("/lines?format=csv&n_upto=10000").send().await;
    answer.assert_status(200);
    assert_eq!(answer.text().lines().count(), 10_001);
    Ok(())
}

#[tokio::test]
async fn a_streamed_csv_is_the_csv_written_whole() {
    let Some((app, db)) = lines("exports_streamed_same", 1_500).await else {
        return;
    };
    let client = Client::new(&app, &db);
    // A page asks for an export written whole; the same rows streamed.
    let whole = client
        .get("/lines?format=csv&ordering=n&page_size=100")
        .send()
        .await;
    assert!(!whole.is_streamed());
    let streamed = client
        .get("/lines?format=csv&ordering=n&n_upto=100")
        .send()
        .await;
    assert!(streamed.is_streamed());
    assert_eq!(whole.text(), streamed.text());
    // Every row of 1,500: two batches, then the end.
    let all = client.get("/lines?format=csv&fields=id,label").send().await;
    assert_eq!(all.chunks().len(), 3);
    assert_eq!(all.text().lines().count(), 1_501);
    assert_eq!(all.text().lines().next(), Some("id,label"));
    // Nothing: no column without an export serializer (as written whole).
    let none = client.get("/lines?format=csv&n_above=99999").send().await;
    assert_eq!(none.text(), "\r\n");
}
