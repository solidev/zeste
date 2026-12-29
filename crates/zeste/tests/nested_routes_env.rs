//! `ZESTE_NESTED_ROUTES`: `off` mounts no nested route whatever the
//! application and its domains say, `on` (or nothing, or an empty
//! variable) leaves them as they say, another value is a setting's
//! problem (and turns nothing off). One test in a binary of its own: the
//! environment is the process's. On PostgreSQL.
#![cfg(all(feature = "testing", feature = "nested-routes"))]

use zeste::api::Api;
use zeste::prelude::*;
use zeste::testing::Client;
use zeste::{Application, Resource, Serializer};

#[derive(Debug, Clone, Model)]
#[model(table = "nest_env_train")]
pub struct Train {
    pub id: TrainId,
}

#[derive(Debug, Clone, Model)]
#[model(table = "nest_env_wagon")]
pub struct Wagon {
    pub id: WagonId,
    #[fk(Train)]
    pub train_id: TrainId,
}

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Train)]
pub struct TrainOut {
    pub id: Option<TrainId>,
}

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Wagon)]
pub struct WagonOut {
    pub id: Option<WagonId>,
}

#[derive(Resource)]
#[resource(model = Train, path = "trains", out = TrainOut)]
#[rule(anyone)]
pub struct Trains;

#[derive(Resource)]
#[resource(model = Wagon, path = "wagons", out = WagonOut, nested(under = Trains, by = train_id))]
#[rule(anyone)]
pub struct Wagons;

fn app() -> Application {
    Application::new("Variables", "1").api(
        Api::new("fleet")
            .nested_routes(true)
            .resource::<Trains>()
            .resource::<Wagons>(),
    )
}

fn set(value: Option<&str>) {
    // SAFETY: this binary has one test, and nothing else reads the
    // environment meanwhile.
    unsafe {
        match value {
            Some(value) => std::env::set_var("ZESTE_NESTED_ROUTES", value),
            None => std::env::remove_var("ZESTE_NESTED_ROUTES"),
        }
    }
}

#[tokio::test]
async fn the_variable_over_the_application() {
    let app = app();
    let Some(db) = zeste::testing::fresh_schema(&app, "nest_env").await else {
        return;
    };
    db.batch_execute(&zeste::schema::ddl(&[
        zeste::schema::Table::of::<Train>(),
        zeste::schema::Table::of::<Wagon>(),
    ]))
    .await
    .unwrap();
    db.batch_execute("INSERT INTO nest_env_train (id) VALUES (1); INSERT INTO nest_env_wagon (id, train_id) VALUES (1, 1);")
        .await
        .unwrap();
    let status = |app: &Application, path: &'static str| {
        let client = Client::new(app, &db);
        async move { client.get(path).unchecked().await.status() }
    };
    for value in [None, Some(""), Some("on"), Some("  ")] {
        set(value);
        assert_eq!(status(&app, "/trains/1/wagons").await, 200, "{value:?}");
        assert!(app.setting_problems().is_empty(), "{value:?}");
    }
    // Off: over the domain that says on; the flat routes stay.
    set(Some("off"));
    assert_eq!(status(&app, "/trains/1/wagons").await, 404);
    assert_eq!(status(&app, "/wagons").await, 200);
    assert!(
        app.openapi()["paths"]
            .get("/trains/{train}/wagons")
            .is_none()
    );
    assert!(!zeste::cli::routes(&app).contains("{train}"));
    assert!(app.unread_settings().is_empty());
    // A value that does not read: said, and nothing turned off.
    set(Some("no"));
    assert_eq!(
        app.setting_problems(),
        ["ZESTE_NESTED_ROUTES=no: expected one of on, off"]
    );
    assert_eq!(status(&app, "/trains/1/wagons").await, 200);
    set(None);
}
