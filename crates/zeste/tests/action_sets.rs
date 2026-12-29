//! A resource whose actions are in three named sets, in three files
//! (`#[actions(set = ..)]`, listed by `#[resource(.., actions(..))]`), and
//! a view of two sets: each action served through the tests' client, axum
//! and actix-web, a rule naming an action of a set, the OpenAPI document
//! listing them all. Two sets that share a name or a route do not compile
//! (`zeste-core/src/action_set_checks.rs`).
#![cfg(all(feature = "testing", feature = "axum", feature = "actix"))]

use zeste::api::{Api, ApiError, Ctx};
use zeste::prelude::*;
use zeste::testing::Client;
use zeste::{Application, Resource, Serializer, View};

#[path = "action_sets/options.rs"]
mod options;
#[path = "action_sets/print.rs"]
mod print;
#[path = "action_sets/scans.rs"]
mod scans;

#[derive(Debug, Clone, Model)]
#[model(table = "aset_project")]
pub struct Project {
    pub id: i64,
    #[column(max_length = 50)]
    pub name: String,
}

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Project)]
pub struct ProjectOut {
    pub id: Option<i64>,
    pub name: Option<String>,
}

/// The projects: their scans, their options, their printing, each a set
/// of its own file. Anyone reads and uploads; printing is the staff's.
#[derive(Resource)]
#[resource(model = Project, path = "projects", out = ProjectOut,
           actions(scans::Scans, options::Options, print::Print))]
#[rule(anyone, actions(list, retrieve, upload, read_options, set_options))]
#[rule(staff)]
pub struct ProjectResource;

/// The board: two sets of one view.
#[derive(View)]
#[view(path = "board", actions(BoardLive, BoardTotals))]
#[rule(anyone)]
pub struct Board;

#[zeste::actions(set = BoardLive)]
impl Board {
    /// What runs now.
    #[action(GET)]
    pub async fn live(_ctx: &Ctx) -> Result<String, ApiError> {
        Ok("live".to_owned())
    }
}

#[zeste::actions(set = BoardTotals)]
impl Board {
    /// What ran.
    #[action(GET)]
    pub async fn totals(_ctx: &Ctx) -> Result<i64, ApiError> {
        Ok(7)
    }
}

fn app() -> Application {
    Application::new("Sets", "1").api(
        Api::new("amc")
            .resource::<ProjectResource>()
            .view::<Board>(),
    )
}

/// The database of a test, its project 1 written.
async fn database(name: &str) -> Option<zeste::db::Db> {
    let db = zeste::testing::fresh_schema(&app(), name).await?;
    db.batch_execute(&zeste::schema::ddl(
        &[zeste::schema::Table::of::<Project>()],
    ))
    .await
    .unwrap();
    db.batch_execute("INSERT INTO aset_project (id, name) VALUES (1, 'algebra')")
        .await
        .unwrap();
    Some(db)
}

#[tokio::test]
async fn each_set_s_actions_are_served() {
    let app = app();
    let Some(db) = database("action_sets").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let upload = client.post("/projects/1/scans").json(&"page 1").await;
    assert_eq!(upload.assert_status(200).json(), "algebra: page 1");
    let read = client.get("/projects/1/options").await;
    assert_eq!(read.assert_status(200).json(), "algebra's options");
    let changed = client.patch("/projects/1/options").json(&"a4").await;
    assert_eq!(changed.assert_status(200).json(), "a4");
    // A rule names the actions, whatever their set: printing is the
    // staff's.
    client.post("/projects/1/print").await.assert_status(401);
    let board = client.get("/board/live").await;
    assert_eq!(board.assert_status(200).json(), "live");
    assert_eq!(
        client.get("/board/totals").await.assert_status(200).json(),
        7
    );
}

#[test]
fn the_document_lists_every_set_s_actions() {
    let document = app().openapi();
    let paths = &document["paths"];
    for (path, method) in [
        ("/projects/{id}/scans", "post"),
        ("/projects/{id}/options", "get"),
        ("/projects/{id}/options", "patch"),
        ("/projects/{id}/print", "post"),
        ("/projects/printers", "get"),
        ("/board/live", "get"),
        ("/board/totals", "get"),
    ] {
        assert!(paths[path][method].is_object(), "{method} {path}");
    }
}

/// `method uri body` through axum: the status and the answer's JSON.
async fn by_axum(app: &Application, db: zeste::db::Db, method: &str, uri: &str) -> String {
    use axum::body::Body;
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let request = axum::http::Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from("\"page 2\""))
        .unwrap();
    let res = app.router(app.state(db)).oneshot(request).await.unwrap();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8_lossy(&bytes).into_owned()
}

#[tokio::test]
async fn axum_and_actix_serve_each_set() {
    use actix_web::{App, test, web};
    let app = app();
    let Some(db) = database("action_sets_servers").await else {
        return;
    };
    let scans = by_axum(&app, db.clone(), "POST", "/projects/1/scans").await;
    assert_eq!(scans, "\"algebra: page 2\"");
    let totals = by_axum(&app, db.clone(), "GET", "/board/totals").await;
    assert_eq!(totals, "7");
    let service = test::init_service(
        App::new()
            .app_data(web::Data::new(app.state(db)))
            .configure(|cfg| app.configure(cfg)),
    )
    .await;
    let options = test::TestRequest::get()
        .uri("/projects/1/options")
        .to_request();
    let body = test::read_body(test::call_service(&service, options).await).await;
    assert_eq!(String::from_utf8_lossy(&body), "\"algebra's options\"");
    let live = test::TestRequest::get().uri("/board/live").to_request();
    let body = test::read_body(test::call_service(&service, live).await).await;
    assert_eq!(String::from_utf8_lossy(&body), "\"live\"");
}
