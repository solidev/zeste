//! A body limit per route: an action's `body_limit`, a plugin's
//! `Route::body_limit`, `ZESTE_BODY_LIMIT` for the others; past it a `413`,
//! through the tests' client, axum and actix-web; `zeste routes`' list of
//! the routes that say their own.
#![cfg(all(feature = "testing", feature = "axum", feature = "actix"))]

use zeste::api::{Answer, Api, ApiError, Plugin, Route, Setup};
use zeste::testing::Client;
use zeste::{Application, View, actions};

#[derive(View)]
#[view(path = "inbox")]
#[rule(anyone)]
pub struct Inbox;

#[actions]
impl Inbox {
    /// A note of a kilobyte at most.
    #[action(POST, path = "small", body_limit = "1 KiB")]
    pub async fn small(#[body] text: String) -> Result<usize, ApiError> {
        Ok(text.len())
    }

    /// A note of 64 KiB at most.
    #[action(POST, path = "large", body_limit = "64 KiB")]
    pub async fn large(#[body] text: String) -> Result<usize, ApiError> {
        Ok(text.len())
    }
}

/// A webhook of 16 bytes at most.
struct Hook;

impl Plugin for Hook {
    fn install(self, setup: &mut Setup<'_>) {
        setup.route(Route::post("/hook", |_| async { Answer::new(204) }).body_limit(16));
    }
}

fn app() -> Application {
    Application::new("Limits", "1")
        .api(Api::new("inbox").view::<Inbox>())
        .with(Hook)
}

/// A JSON string of `n` bytes, its quotes included.
fn note(n: usize) -> String {
    format!("\"{}\"", "x".repeat(n - 2))
}

#[test]
fn routes_say_their_own_limits() {
    let limits = app().body_limits();
    assert_eq!(
        limits,
        [
            ("POST", "/inbox/small".to_owned(), 1024),
            ("POST", "/inbox/large".to_owned(), 64 << 10),
            ("POST", "/hook".to_owned(), 16),
        ]
    );
}

#[tokio::test]
async fn the_client_refuses_past_the_routes_limit() {
    let app = app();
    let Some(db) = zeste::testing::fresh_schema(&app, "body_limits").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let post = |path: &'static str, n: usize| {
        client
            .post(path)
            .body("application/json", note(n))
            .unchecked()
    };
    assert_eq!(post("/inbox/small", 1024).await.status(), 200);
    assert_eq!(post("/inbox/small", 1025).await.status(), 413);
    assert_eq!(post("/inbox/large", 2048).await.status(), 200);
    assert_eq!(post("/inbox/large", (64 << 10) + 1).await.status(), 413);
    assert_eq!(post("/hook", 16).await.status(), 204);
    assert_eq!(post("/hook", 17).await.status(), 413);
}

#[tokio::test]
async fn axum_reads_up_to_the_routes_limit() {
    use axum::body::Body;
    use tower::ServiceExt;
    let app = app();
    let Some(db) = zeste::testing::fresh_schema(&app, "body_limits_axum").await else {
        return;
    };
    let router = app.router(app.state(db));
    for (path, n, status) in [
        ("/inbox/small", 1024, 200),
        ("/inbox/small", 2048, 413),
        ("/inbox/large", 2048, 200),
        ("/hook", 17, 413),
    ] {
        let request = axum::http::Request::post(path)
            .header("content-type", "application/json")
            .body(Body::from(note(n)))
            .unwrap();
        let res = router.clone().oneshot(request).await.unwrap();
        assert_eq!(res.status(), status, "{path} {n}");
    }
}

#[tokio::test]
async fn actix_reads_up_to_the_routes_limit() {
    use actix_web::{App, test, web};
    let app = app();
    let Some(db) = zeste::testing::fresh_schema(&app, "body_limits_actix").await else {
        return;
    };
    let state = app.state(db);
    let service = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(|cfg| app.configure(cfg)),
    )
    .await;
    for (path, n, status) in [
        ("/inbox/small", 1024, 200),
        ("/inbox/small", 2048, 413),
        ("/inbox/large", 2048, 200),
        ("/hook", 17, 413),
    ] {
        let request = test::TestRequest::post()
            .uri(path)
            .insert_header(("content-type", "application/json"))
            .set_payload(note(n))
            .to_request();
        let res = test::call_service(&service, request).await;
        assert_eq!(res.status().as_u16(), status, "{path} {n}");
    }
}
