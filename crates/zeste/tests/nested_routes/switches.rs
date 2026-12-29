//! The resource's own routes kept or not, the switches (the application's,
//! a domain's), the trailing slash on both frameworks, and `zeste check`'s
//! problems.

use super::*;

#[tokio::test]
async fn the_own_routes_are_kept_unless_flat_is_false() {
    let app = app();
    let Some(db) = database(&app, "nest_flat").await else {
        return;
    };
    let client = Client::new(&app, &db);
    client.get("/notes").await.assert_status(200);
    client.get("/notes/3").await.assert_status(200);
    client.get("/stations").await.assert_status(200);
    // Wagons: under their train only.
    client.get("/wagons").unchecked().await.assert_status(404);
    client.get("/wagons/1").unchecked().await.assert_status(404);
    let wagons = client.get("/trains/1/wagons").await;
    assert_eq!(ids(&wagons.json()), [1, 2]);
    client
        .get("/trains/2/wagons/1")
        .unchecked()
        .await
        .assert_status(404);
    // Not in the document either.
    let document = app.openapi();
    assert!(document["paths"].get("/wagons").is_none());
    assert!(document["paths"].get("/trains/{train}/wagons").is_some());
}

#[tokio::test]
async fn the_switches_turn_the_nested_routes_off() {
    // The application's.
    let off = app().nested_routes(false);
    let Some(db) = database(&off, "nest_switch_app").await else {
        return;
    };
    let client = Client::new(&off, &db);
    client
        .get("/stations/st_1/notes")
        .unchecked()
        .await
        .assert_status(404);
    client.get("/notes").await.assert_status(200);
    // A resource that keeps its nested forms only: nothing served, and
    // `check` says so.
    client.get("/wagons").unchecked().await.assert_status(404);
    client
        .get("/trains/1/wagons")
        .unchecked()
        .await
        .assert_status(404);
    assert!(
        off.openapi()["paths"]
            .get("/stations/{station}/notes")
            .is_none()
    );
    assert!(!zeste::cli::routes(&off).contains("{station}"));
    let problems = off.route_problems();
    assert!(
        problems
            .iter()
            .any(|p| p.starts_with("/wagons: it keeps its nested forms only")),
        "{problems:?}"
    );

    // A domain's, over the application's.
    let fleet_off = Application::new("Nested", "1")
        .api(
            Api::new("network")
                .resource::<RegionResource>()
                .resource::<StationResource>()
                .resource::<NoteResource>(),
        )
        .api(
            Api::new("fleet")
                .nested_routes(false)
                .resource::<TrainResource>()
                .resource::<WagonResource>(),
        );
    let client = Client::new(&fleet_off, &db);
    client.get("/stations/st_1/notes").await.assert_status(200);
    client
        .get("/trains/1/wagons")
        .unchecked()
        .await
        .assert_status(404);
    // The application off, a domain on.
    let network_on = Application::new("Nested", "1").nested_routes(false).api(
        Api::new("network")
            .nested_routes(true)
            .resource::<RegionResource>()
            .resource::<StationResource>()
            .resource::<NoteResource>(),
    );
    let client = Client::new(&network_on, &db);
    client.get("/stations/st_1/notes").await.assert_status(200);
}

#[tokio::test]
async fn the_trailing_slash_and_both_frameworks() {
    let app = app().trailing_slash(TrailingSlash::Always);
    let Some(db) = database(&app, "nest_slash").await else {
        return;
    };
    let client = Client::new(&app, &db);
    client.get("/stations/st_1/notes/").await.assert_status(200);
    client
        .get("/regions/1/stations/st_1/notes/1/")
        .await
        .assert_status(200);
    client
        .get("/stations/st_1/notes")
        .unchecked()
        .await
        .assert_status(404);
    assert!(
        app.openapi()["paths"]
            .get("/stations/{station}/notes/")
            .is_some()
    );

    // axum and actix-web: the nested routes beside the resources' own
    // (`/stations/{id}` and `/stations/{station}/notes`), the deepest
    // first.
    let app = self::app();
    let state: AppState = app.state(db.clone());
    let expected = [
        ("/stations/st_1/notes", 200),
        ("/stations/st_1", 200),
        ("/stations", 200),
        ("/regions/1/stations", 200),
        ("/regions/1/stations/st_1/notes/2", 200),
        ("/regions/1/stations/st_3/notes", 404),
        ("/stations/st_1/notes/3", 404),
        ("/trains/1/wagons", 200),
        ("/wagons", 404),
    ];
    for (path, status) in expected {
        let request = axum::http::Request::builder()
            .uri(path)
            .body(Body::empty())
            .unwrap();
        let res = app.router(state.clone()).oneshot(request).await.unwrap();
        let got = res.status().as_u16();
        let _ = res.into_body().collect().await;
        assert_eq!(got, status, "axum: {path}");
    }
    use actix_web::{App, test, web};
    let service = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(|cfg| app.configure(cfg)),
    )
    .await;
    for (path, status) in expected {
        let request = test::TestRequest::get().uri(path).to_request();
        let res = test::call_service(&service, request).await;
        assert_eq!(res.status().as_u16(), status, "actix-web: {path}");
    }
}

#[test]
fn check_says_what_is_wrong() {
    // A parent that is not mounted.
    let alone = Application::new("Nested", "1").api(Api::new("network").resource::<NoteResource>());
    let problems = alone.route_problems();
    assert!(
        problems.iter().any(|p| p
            == "/stations/{station}/notes: its parent `StationResource` is not mounted in the \
                application: mount it (`Api::resource::<StationResource>()`), whose rules and \
                query say which of its objects a user may see"),
        "{problems:?}"
    );
    // Two forms at one path.
    let twice = app().api(Api::new("again").resource::<OtherNotes>());
    let problems = twice.route_problems();
    assert!(
        problems.iter().any(|p| p
            == "/stations/{station}/notes: two nested forms at one path, `notes` nested as \
                `station` and `notes` nested as `station`: a client reaches one only; give one \
                of them another path"),
        "{problems:?}"
    );
    assert!(
        !problems.iter().any(|p| p.contains("is served twice")),
        "{problems:?}"
    );
    // A parent nobody may retrieve.
    let closed = Application::new("Nested", "1")
        .api(Api::new("x").resource::<Closed>().resource::<UnderClosed>());
    let problems = closed.route_problems();
    assert!(
        problems.iter().any(|p| p
            == "/closed/{train}/wagons: no rule of its parent `Closed` lets anyone retrieve it: \
                every route of this form answers 404"),
        "{problems:?}"
    );
}

/// Notes again, under stations: a second form at one path.
#[derive(Resource)]
#[resource(model = Note, path = "notes", out = NoteOut,
           nested(under = StationResource, by = station_id, flat = false))]
#[rule(anyone)]
pub struct OtherNotes;

/// Trains nobody may retrieve.
#[derive(Resource)]
#[resource(model = Train, path = "closed", out = TrainOut)]
#[rule(anyone, actions(list))]
pub struct Closed;

#[derive(Resource)]
#[resource(model = Wagon, path = "wagons", out = WagonOut,
           nested(under = Closed, by = train_id))]
#[rule(anyone)]
pub struct UnderClosed;
