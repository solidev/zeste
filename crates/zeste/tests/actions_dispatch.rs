//! A `GET` and a `PATCH` at one path (options read and changed), two
//! actions of two names: each runs its own function, through the tests'
//! client, axum and actix-web. Two actions of one name do not compile
//! (`zeste-core/src/view_checks.rs`): a request finds its action by name.
#![cfg(all(feature = "testing", feature = "axum", feature = "actix"))]

use zeste::api::{Api, ApiError};
use zeste::testing::Client;
use zeste::{Application, View, actions};

#[derive(View)]
#[view(path = "project")]
#[rule(anyone)]
pub struct Project;

#[actions]
impl Project {
    /// The options, read.
    #[action(GET, name = "options")]
    pub async fn get_options() -> Result<String, ApiError> {
        Ok("read".to_owned())
    }

    /// The options, changed.
    #[action(PATCH, path = "options")]
    pub async fn set_options(#[body] value: String) -> Result<String, ApiError> {
        Ok(format!("changed to {value}"))
    }
}

fn app() -> Application {
    Application::new("Dispatch", "1").api(Api::new("amc").view::<Project>())
}

#[tokio::test]
async fn each_method_runs_its_own_action() {
    let app = app();
    let Some(db) = zeste::testing::fresh_schema(&app, "actions_dispatch").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let read = client.get("/project/options").await;
    assert_eq!(read.assert_status(200).json(), "read");
    let changed = client.patch("/project/options").json(&"x").await;
    assert_eq!(changed.assert_status(200).json(), "changed to x");
}

/// `method path [body]` through axum: the answer's JSON.
async fn by_axum(app: &Application, db: zeste::db::Db, method: &str, body: &str) -> String {
    use axum::body::Body;
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let request = axum::http::Request::builder()
        .method(method)
        .uri("/project/options")
        .header("content-type", "application/json")
        .body(Body::from(body.to_owned()))
        .unwrap();
    let res = app.router(app.state(db)).oneshot(request).await.unwrap();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8_lossy(&bytes).into_owned()
}

#[tokio::test]
async fn axum_and_actix_run_each_method_s_action() {
    use actix_web::{App, test, web};
    let app = app();
    let Some(db) = zeste::testing::fresh_schema(&app, "actions_dispatch_servers").await else {
        return;
    };
    assert_eq!(by_axum(&app, db.clone(), "GET", "").await, "\"read\"");
    assert_eq!(
        by_axum(&app, db.clone(), "PATCH", "\"x\"").await,
        "\"changed to x\""
    );
    let service = test::init_service(
        App::new()
            .app_data(web::Data::new(app.state(db)))
            .configure(|cfg| app.configure(cfg)),
    )
    .await;
    let patch = test::TestRequest::patch()
        .uri("/project/options")
        .insert_header(("content-type", "application/json"))
        .set_payload("\"y\"")
        .to_request();
    let body = test::read_body(test::call_service(&service, patch).await).await;
    assert_eq!(String::from_utf8_lossy(&body), "\"changed to y\"");
}
