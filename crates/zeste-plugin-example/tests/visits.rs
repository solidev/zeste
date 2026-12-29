//! The plugin in an application: its calls counted and kept, a resource
//! skipped by the typed setting, another by its option, what a test reads
//! (`t.visits()`), its column type written and compared. On PostgreSQL.

// ANCHOR: test
use zeste::prelude::*;
use zeste::testing::Test;
use zeste_plugin_example::{Money, Visit, Visits, VisitsTest, expensive};

/// The application's model, its resources: one kept, one skipped by the
/// application's setting, one by its own option.
#[derive(Debug, Clone, Model, serde::Serialize)]
#[model(table = "visits_station")]
pub struct Station {
    pub id: StationId,
    pub name: String,
}

#[zeste::serializer(model = Station, fields = all)]
pub struct StationOut {}

#[derive(zeste::Resource)]
#[resource(model = Station, path = "stations", out = StationOut)]
#[rule(anyone)]
pub struct Stations;

#[derive(zeste::Resource)]
#[resource(model = Station, path = "quiet", out = StationOut)]
#[rule(anyone)]
pub struct Quiet;

#[derive(zeste::Resource)]
#[resource(model = Station, path = "unseen", out = StationOut, options(visits = false))]
#[rule(anyone)]
pub struct Unseen;

fn app() -> zeste::Application {
    let api = zeste::api::Api::new("stations")
        .resource::<Stations>()
        .resource::<Quiet>()
        .resource::<Unseen>();
    zeste::Application::new("Stations", "1")
        .api(api)
        .with(Visits::new().skip::<Quiet>())
}

#[tokio::test]
async fn the_calls_are_kept() {
    let app = app();
    let Some(db) = zeste::testing::fresh_schema(&app, "plugin_example").await else {
        return;
    };
    db.batch_execute(&zeste::schema::ddl(
        &[zeste::schema::Table::of::<Station>()],
    ))
    .await
    .unwrap();
    let t = Test::new(app, db);
    for path in ["/stations", "/quiet", "/unseen", "/stations"] {
        assert_eq!(t.client().get(path).await.status(), 200);
    }
    // Two calls of `/stations` kept; `/quiet` and `/unseen` skipped.
    assert_eq!(t.visits(), 2);
    let kept = t.db.all(&Query::<Visit>::new()).await.unwrap();
    assert_eq!(kept.len(), 2);
    assert_eq!(kept[0].spent, Money(0));
    // The crate's type compared in a query.
    let insert = Insert::<Visit>::new()
        .value(Visit::path(), "/expensive")
        .value(Visit::spent(), Money(25_000));
    t.db.insert(&insert).await.unwrap();
    let expensive = t.db.all(&expensive()).await.unwrap();
    assert_eq!(expensive.len(), 1);
    assert_eq!(expensive[0].path, "/expensive");
    // Nothing the plugin's `zeste check` refuses.
    assert!(t.app.plugin_problems().is_empty());
}
// ANCHOR_END: test
