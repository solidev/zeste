//! The application's fallback (`Setup::fallback`): what answers a path no
//! route serves, whatever its method, through axum, actix-web and the
//! test client; the routes it does not hide. On PostgreSQL (the
//! application's state wants a database).
#![cfg(all(feature = "testing", feature = "axum", feature = "actix"))]

use axum::body::Body;
use http_body_util::BodyExt;
use tower::ServiceExt;
use zeste::Application;
use zeste::api::{Answer, AppState, Plugin, Route, Setup};
use zeste::testing::Client;

struct Site;

impl Plugin for Site {
    fn install(self, setup: &mut Setup<'_>) {
        setup.route(Route::get("/known", |_| async {
            let mut answer = Answer::new(200);
            answer.body = b"known".to_vec();
            answer
        }));
        setup.fallback(|call| async move {
            let mut answer = Answer::new(404);
            answer.set_header("content-type", "text/html; charset=utf-8");
            answer.body = format!("<h1>No {}</h1>", call.rest.unwrap_or_default()).into_bytes();
            answer
        });
    }
}

async fn served(schema: &str) -> Option<(Application, AppState)> {
    let app = Application::new("Site", "1").with(Site);
    let db = zeste::testing::fresh_schema(&app, schema).await?;
    let state = app.state(db);
    Some((app, state))
}

#[tokio::test]
async fn the_fallback_answers_what_no_route_serves() {
    let Some((app, state)) = served("fallback_client").await else {
        return;
    };
    let client = Client::new(&app, &state.db);
    assert_eq!(client.get("/known").unchecked().await.text(), "known");
    let missing = client.get("/no/such/page").unchecked().await;
    assert_eq!(
        (missing.status(), missing.text()),
        (404, "<h1>No /no/such/page</h1>".to_owned())
    );
    let posted = client.post("/nothing").unchecked().await;
    assert_eq!(posted.status(), 404);
}

#[tokio::test]
async fn axum_and_actix_answer_the_fallback() {
    let Some((app, state)) = served("fallback_servers").await else {
        return;
    };
    let request = axum::http::Request::builder()
        .uri("/no/page")
        .body(Body::empty())
        .unwrap();
    let res = app.router(state.clone()).oneshot(request).await.unwrap();
    assert_eq!(res.status(), 404);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(body, "<h1>No /no/page</h1>");

    use actix_web::{App, test, web};
    let service = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(|cfg| app.configure(cfg)),
    )
    .await;
    let res = test::call_service(&service, test::TestRequest::get().uri("/x/y").to_request()).await;
    assert_eq!(res.status().as_u16(), 404);
    let body = actix_web::body::to_bytes(res.into_body())
        .await
        .ok()
        .unwrap();
    assert_eq!(body, "<h1>No /x/y</h1>");
    let known = test::call_service(
        &service,
        test::TestRequest::get().uri("/known").to_request(),
    )
    .await;
    assert_eq!(known.status().as_u16(), 200);
}
