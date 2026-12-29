//! Plugins on the railway: a plugin of the test's own (a hook, a route, an
//! observer, a service), then zeste's. Served by axum, on PostgreSQL.
//!
//! The helpers, the plugin of its own, metrics, the audit log, health and
//! the options are here; in `plugins/`: the cache, the storage, the
//! behaviours, the images.
#![cfg(feature = "axum")]

mod common;

use zeste::testing::{Multipart, Test};

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::Value;
use zeste::api::{Answer, Around, BoxFuture, Call, Next, Plugin, Route, Setup};
use zeste::db::observe::{Observe, Statement};

/// A request through the application's router, as the superuser.
async fn send(
    app: &zeste::Application,
    state: &zeste::api::AppState,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (u16, Vec<(String, String)>, Vec<u8>) {
    request(app, state, Some("root-token"), method, uri, body, &[]).await
}

/// A request as `token` (anonymous without), with headers of its own,
/// through the tests' client.
async fn request(
    app: &zeste::Application,
    state: &zeste::api::AppState,
    token: Option<&str>,
    method: &str,
    uri: &str,
    body: Option<Value>,
    headers: &[(&str, &str)],
) -> (u16, Vec<(String, String)>, Vec<u8>) {
    let client = zeste::testing::Client::with_state(app, state.clone());
    let mut request = client.request(method, uri);
    if let Some(token) = token {
        request = request.token(token);
    }
    for (name, value) in headers {
        request = request.header(name, value);
    }
    if let Some(body) = body {
        request = request.json(&body);
    }
    let answer = request.await;
    (
        answer.status(),
        answer.headers().to_vec(),
        answer.bytes().to_vec(),
    )
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.as_str())
}

/// Counts what it is told.
#[derive(Default)]
struct Counter {
    calls: AtomicUsize,
    statements: AtomicUsize,
    committed: std::sync::Mutex<Vec<&'static str>>,
}

struct Tag(Arc<Counter>);

impl Around for Tag {
    fn around<'a>(&'a self, call: &'a Call<'a>, next: Next<'a>) -> BoxFuture<'a, Answer> {
        Box::pin(async move {
            self.0.calls.fetch_add(1, Ordering::SeqCst);
            let mut answer = next.run(call).await;
            answer.set_header("x-resource", call.path());
            answer.set_header("x-operation", call.operation.name());
            answer
        })
    }
}

struct Watch(Arc<Counter>);

impl Observe for Watch {
    fn statement(&self, _: &Statement<'_>) {
        self.0.statements.fetch_add(1, Ordering::SeqCst);
    }

    fn committed(&self, _: &str, tables: &[&'static str]) {
        self.0.committed.lock().unwrap().extend_from_slice(tables);
    }
}

struct Greeting(&'static str);

struct Counted(Arc<Counter>);

impl Plugin for Counted {
    fn install(self, setup: &mut Setup<'_>) {
        setup
            .service(Greeting("hello"))
            .around(Tag(self.0.clone()))
            .observe(Arc::new(Watch(self.0.clone())))
            .route(Route::get("/ping", |call| async move {
                let greeting = call.state.services.get::<Greeting>().map_or("", |g| g.0);
                Answer::value(200, &serde_json::json!({ "pong": greeting }))
            }))
            .route(Route::get("/echo/*", |call| async move {
                Answer::value(200, &serde_json::json!({ "rest": call.rest }))
            }));
    }
}

#[zeste::test(schema, seed = "../seed.sql")]
async fn a_plugin_of_its_own(t: Test) {
    let db = t.db.clone();
    let counter = Arc::new(Counter::default());
    let app = sample::app().with(Counted(counter.clone()));
    let state = app.state(db);

    let (status, headers, _) = send(&app, &state, "GET", "/stations", None).await;
    assert_eq!(status, 200);
    assert_eq!(header(&headers, "x-resource"), Some("stations"));
    assert_eq!(header(&headers, "x-operation"), Some("list"));
    assert_eq!(counter.calls.load(Ordering::SeqCst), 1);
    assert!(
        counter.statements.load(Ordering::SeqCst) >= 2,
        "count and rows"
    );
    assert!(
        counter.committed.lock().unwrap().is_empty(),
        "a read commits nothing"
    );

    // A write is told once committed, with its table.
    let (status, _, body) = send(
        &app,
        &state,
        "PATCH",
        "/stations/1",
        Some(serde_json::json!({ "name": "Gare renamed" })),
    )
    .await;
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    assert_eq!(*counter.committed.lock().unwrap(), vec!["network_station"]);

    // A refused write is not.
    counter.committed.lock().unwrap().clear();
    let (status, _, _) = send(
        &app,
        &state,
        "PATCH",
        "/stations/1",
        Some(serde_json::json!({ "region": 999_999 })),
    )
    .await;
    assert_eq!(status, 400);
    assert!(counter.committed.lock().unwrap().is_empty());

    // Routes that are not resources, with a service.
    let (status, _, body) = send(&app, &state, "GET", "/ping", None).await;
    assert_eq!(status, 200);
    assert_eq!(body, br#"{"pong":"hello"}"#);
    let (_, _, body) = send(&app, &state, "GET", "/echo/a/b.txt", None).await;
    assert_eq!(body, br#"{"rest":"a/b.txt"}"#);
}

#[zeste::test(schema, seed = "../seed.sql")]
async fn metrics(t: Test) {
    let db = t.db.clone();
    let app = sample::app();
    let state = app.state(db);
    send(&app, &state, "GET", "/stations", None).await;
    send(&app, &state, "GET", "/stations/1", None).await;
    send(&app, &state, "GET", "/stations/999999", None).await;
    send(
        &app,
        &state,
        "PATCH",
        "/stations/1",
        Some(serde_json::json!({ "name": "Gare renamed" })),
    )
    .await;
    let (status, headers, body) = send(&app, &state, "GET", "/metrics", None).await;
    assert_eq!(status, 200);
    assert!(
        header(&headers, "content-type")
            .unwrap()
            .starts_with("application/openmetrics-text")
    );
    let text = String::from_utf8(body).unwrap();
    for line in [
        r#"zeste_requests_total{resource="stations",operation="list",method="GET",status="200"} 1"#,
        r#"zeste_requests_total{resource="stations",operation="retrieve",method="GET",status="200"} 1"#,
        r#"zeste_requests_total{resource="stations",operation="retrieve",method="GET",status="404"} 1"#,
        r#"zeste_requests_total{resource="stations",operation="partial_update",method="PATCH",status="200"} 1"#,
        r#"zeste_writes_committed_total{database="default",table="network_station"} 1"#,
        r#"zeste_statements_total{database="default",kind="update",table="network_station",outcome="ok"} 1"#,
        r#"zeste_db_connections{database="default",server="0",state="max"}"#,
    ] {
        assert!(text.contains(line), "{line}\n---\n{text}");
    }
    assert!(text.contains("zeste_request_duration_seconds_bucket"));
}

#[zeste::test(seed = "../seed.sql")]
async fn audit_log(t: Test) {
    let root = t.client().token("root-token");
    root.get("/stations?page_size=2&ordering=name").await;
    root.get("/stations/1").await;
    // A reservation is logged with its body, without its secrets.
    root.patch("/reservations/00000000-0000-7000-8000-000000000201")
        .json(&serde_json::json!({
            "note": "window",
            "password": "hunter2",
            "nested": { "token": "t", "keep": 1 },
        }))
        .await;
    // In a test's transaction, each call is written as it ends.
    let audit = t.state().services.get::<zeste::audit::Audit>().unwrap();
    assert_eq!(audit.written(), 3);

    use zeste::audit::AuditRow;
    let rows =
        t.db.all(&zeste::prelude::Query::<AuditRow>::all().order_by([AuditRow::id().asc()]))
            .await
            .unwrap();
    assert_eq!(rows.len(), 3);
    let list = &rows[0];
    assert_eq!(
        (list.method.as_str(), list.operation.as_str()),
        ("GET", "list")
    );
    assert_eq!(list.resource, "stations");
    assert_eq!(list.url, "/stations?page_size=2&ordering=name");
    assert_eq!(list.object, None);
    assert_eq!(
        *list.params,
        serde_json::json!({ "page_size": ["2"], "ordering": ["name"] })
    );
    assert_eq!((list.status, list.user_id), (200, Some(1)));
    assert_eq!(list.data, None, "no body unless asked for");
    assert_eq!(rows[1].operation, "retrieve");
    assert_eq!(rows[1].object.as_deref(), Some("1"));
    assert_eq!(rows[2].operation, "partial_update");
    assert_eq!(
        rows[2].data.as_deref(),
        Some(&serde_json::json!({ "note": "window", "nested": { "keep": 1 } }))
    );
}

/// A form with fields and files, as a browser sends it.
fn form(fields: &[(&str, &str)], files: &[(&str, &str, &str, &[u8])]) -> Multipart {
    let mut form = Multipart::new();
    for (name, value) in fields {
        form = form.text(name, value);
    }
    for (name, filename, kind, content) in files {
        form = form.file(name, filename, kind, content.to_vec());
    }
    form
}

async fn send_form(
    app: &zeste::Application,
    state: &zeste::api::AppState,
    uri: &str,
    form: Multipart,
) -> (u16, Value) {
    send_form_as(app, state, "PATCH", uri, form).await
}

/// A PNG of `width` × `height`.
fn png(width: u32, height: u32) -> Vec<u8> {
    let image = image::RgbaImage::from_pixel(width, height, image::Rgba([30, 120, 200, 255]));
    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(image)
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .unwrap();
    out
}

async fn send_form_as(
    app: &zeste::Application,
    state: &zeste::api::AppState,
    method: &str,
    uri: &str,
    form: Multipart,
) -> (u16, Value) {
    let answer = zeste::testing::Client::with_state(app, state.clone())
        .token("root-token")
        .request(method, uri)
        .multipart(form)
        .await;
    (answer.status(), answer.json())
}

/// `/status` answers; `/ready` runs the database's, the plugins' and the
/// application's checks, and fails when any fails.
#[zeste::test(seed = "../seed.sql")]
async fn health(t: Test) {
    let db = t.db.clone();
    let json = |bytes: Vec<u8>| serde_json::from_slice::<Value>(&bytes).unwrap();
    let app = sample::app();
    let state = app.state(db.clone());
    let (status, _, body) = request(&app, &state, None, "GET", "/status", None, &[]).await;
    assert_eq!(
        (status, json(body)),
        (200, serde_json::json!({ "status": "OK" }))
    );
    let (status, headers, body) = request(&app, &state, None, "GET", "/ready", None, &[]).await;
    let ready = json(body);
    assert_eq!(status, 200, "{ready}");
    assert_eq!(header(&headers, "cache-control"), Some("no-store"));
    for check in ["database:default", "cache", "storage"] {
        assert_eq!(ready["checks"][check]["ok"], true, "{check}: {ready}");
    }

    // A check of the application's that fails: the pod is not ready.
    let app = sample::app().health("upstream", |_| async { Err("refused".to_owned()) });
    let state = app.state(db);
    let (status, _, body) = request(&app, &state, None, "GET", "/ready", None, &[]).await;
    let ready = json(body);
    assert_eq!(status, 503, "{ready}");
    assert_eq!(ready["status"], "FAIL");
    assert_eq!(ready["checks"]["upstream"]["error"], "refused");
    assert_eq!(ready["checks"]["database:default"]["ok"], true);

    // A Redis that does not answer: the cache serves as an empty one, but
    // the pod is not ready.
    let app = sample::bare_app()
        .with(zeste::health::Health::new())
        .with(zeste::cache::Cache::redis("redis://127.0.0.1:1").unwrap());
    let state = app.state(common::seeded("plugins_health").await.unwrap());
    let (status, _, body) = request(&app, &state, None, "GET", "/ready", None, &[]).await;
    let ready = json(body);
    assert_eq!(status, 503, "{ready}");
    assert_eq!(ready["checks"]["cache"]["ok"], false, "{ready}");
}

/// A resource's options are those its application's plugins read: without
/// the cache, the trains' `cache_ttl` is reported.
#[test]
fn options_no_plugin_reads() {
    assert_eq!(sample::app().option_problems(), Vec::<String>::new());
    let problems = sample::bare_app().option_problems();
    assert!(
        problems
            .iter()
            .any(|p| p.starts_with("/trains: the option `cache_ttl` is read by no plugin")),
        "{problems:?}"
    );
    // With the cache installed, read.
    let app = sample::bare_app().with(zeste::cache::Cache::memory());
    assert!(
        app.option_problems().is_empty(),
        "{:?}",
        app.option_problems()
    );
}

#[path = "plugins/cache.rs"]
mod cache;

#[path = "plugins/cache_by.rs"]
mod cache_by;

#[path = "plugins/storage.rs"]
mod storage;

#[path = "plugins/behaviours.rs"]
mod behaviours;

#[path = "plugins/images.rs"]
mod images;
