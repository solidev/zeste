//! The throttle's variables: `ZESTE_THROTTLE_ANON` and `ZESTE_THROTTLE_USER`
//! over the application's rates (and turning throttling on when it has
//! none), `ZESTE_THROTTLE=off`, a variable set to nothing as one not set,
//! a rate that does not read said as a setting's problem. One test in a
//! binary of its own: the environment is the process's. On PostgreSQL.
#![cfg(feature = "testing")]

use zeste::api::Api;
use zeste::api::throttle::Throttle;
use zeste::prelude::*;
use zeste::testing::Client;
use zeste::{Application, Resource, Serializer};

#[derive(Debug, Clone, Model)]
#[model(table = "thr_env_station")]
pub struct Station {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Station)]
pub struct StationOut {
    pub id: Option<i64>,
}

#[derive(Resource)]
#[resource(model = Station, path = "stations", out = StationOut)]
#[rule(anyone)]
pub struct Stations;

fn app() -> Application {
    Application::new("Variables", "1").api(Api::new("network").resource::<Stations>())
}

/// How many of `n` GETs are answered 200, from a state built now.
async fn served(app: &Application, db: &Db, n: usize) -> usize {
    let client = Client::new(app, db);
    let mut ok = 0;
    for _ in 0..n {
        if client.get("/stations").await.status() == 200 {
            ok += 1;
        }
    }
    ok
}

fn set(name: &str, value: Option<&str>) {
    // SAFETY: this binary has one test, and nothing else reads the
    // environment meanwhile.
    unsafe {
        match value {
            Some(value) => std::env::set_var(name, value),
            None => std::env::remove_var(name),
        }
    }
}

#[tokio::test]
async fn the_variables_over_the_application() {
    let app = app();
    let Some(db) = zeste::testing::fresh_schema(&app, "thr_env").await else {
        return;
    };
    db.batch_execute(&zeste::schema::ddl(
        &[zeste::schema::Table::of::<Station>()],
    ))
    .await
    .unwrap();
    for name in [
        "ZESTE_THROTTLE",
        "ZESTE_THROTTLE_ANON",
        "ZESTE_THROTTLE_USER",
    ] {
        set(name, None);
    }
    // No rate: nothing throttled.
    assert_eq!(served(&app, &db, 5).await, 5);
    // A variable turns it on, without a rate in the code.
    set("ZESTE_THROTTLE_ANON", Some("2/hour"));
    assert_eq!(served(&app, &db, 5).await, 2);
    assert!(app.openapi()["paths"]["/stations"]["get"]["responses"]["429"].is_object());
    // Over the application's rate.
    let rated = self::app().throttle(Throttle::anonymous("4/hour"));
    assert_eq!(served(&rated, &db, 5).await, 2);
    // Set to nothing: as one not set, the application's rate.
    set("ZESTE_THROTTLE_ANON", Some(""));
    assert_eq!(served(&rated, &db, 5).await, 4);
    // Off: nothing, whatever the rates.
    set("ZESTE_THROTTLE", Some("off"));
    assert_eq!(served(&rated, &db, 5).await, 5);
    assert!(rated.openapi()["paths"]["/stations"]["get"]["responses"]["429"].is_null());
    set("ZESTE_THROTTLE", Some("on"));
    assert_eq!(served(&rated, &db, 5).await, 4);
    // What does not read is said, as the other settings are.
    set("ZESTE_THROTTLE", Some("no"));
    set("ZESTE_THROTTLE_USER", Some("10 per hour"));
    let problems = app.setting_problems();
    assert!(
        problems
            .iter()
            .any(|p| p == "ZESTE_THROTTLE=no: expected one of on, off"),
        "{problems:?}"
    );
    assert!(
        problems
            .iter()
            .any(|p| p.starts_with("ZESTE_THROTTLE_USER=10 per hour: `10 per hour` is not a rate")),
        "{problems:?}"
    );
    for name in [
        "ZESTE_THROTTLE",
        "ZESTE_THROTTLE_ANON",
        "ZESTE_THROTTLE_USER",
    ] {
        set(name, None);
    }
}
