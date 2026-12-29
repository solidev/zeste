//! A streamed body (`Answer::streamed`): sent in pieces, as they come, by
//! axum, actix-web and the test client; its length when it says one (a
//! file); an error from the stream ends the body there. Server-sent
//! events: their names (`named`, an enum of events), ids, `retry:`. On PostgreSQL (the application's state wants a database).
#![cfg(all(feature = "testing", feature = "axum", feature = "actix"))]

use axum::body::Body;
use futures_util::stream;
use http_body_util::BodyExt;
use std::time::Duration;
use zeste::Application;

use tower::ServiceExt;
use zeste::api::{Answer, AppState, Bytes, Plugin, Route, Setup, Sse};
use zeste::testing::Client;

/// Two routes: three pieces, and a piece then an error.
struct Streams;

/// A run's progress.
#[derive(serde::Serialize, zeste::JsonSchema)]
struct Progress {
    done: u32,
}

/// The events of a run, each named.
#[derive(zeste::SseEvents)]
enum RunEvent {
    Progress(Progress),
    Line(String),
    #[sse(name = "finished")]
    Done,
}

fn pieces() -> Vec<Result<Bytes, std::io::Error>> {
    ["one\n", "two\n", "three\n"]
        .into_iter()
        .map(|piece| Ok(Bytes::from(piece)))
        .collect()
}

fn broken() -> Vec<Result<Bytes, std::io::Error>> {
    vec![
        Ok(Bytes::from("half")),
        Err(std::io::Error::other("the database went away")),
    ]
}

impl Plugin for Streams {
    fn install(self, setup: &mut Setup<'_>) {
        setup.route(Route::get("/numbers", |_| async {
            Answer::streamed(200, "text/plain", stream::iter(pieces()))
        }));
        setup.route(Route::get("/sized", |_| async {
            let mut answer = Answer::streamed(200, "text/plain", stream::iter(pieces()));
            answer.set_header("content-length", "14");
            answer
        }));
        setup.route(Route::get("/events", |_| async {
            let numbers = stream::iter([1, 2, 3, 4]);
            Sse::new(numbers)
                .named("n")
                .until(|n| *n == 3)
                .into_answer()
        }));
        setup.route(Route::get("/ids", |_| async {
            // An id with a line break: that event goes without one.
            let id = |n: &u32| match n {
                2 => "two\nlines".to_owned(),
                n => n.to_string(),
            };
            Sse::new(stream::iter([1u32, 2, 3]))
                .ids(id)
                .retry(Duration::from_millis(2500))
                .into_answer()
        }));
        setup.route(Route::get("/run", |_| async {
            let events = [
                RunEvent::Progress(Progress { done: 1 }),
                RunEvent::Line("a line".to_owned()),
                RunEvent::Done,
            ];
            let step = |event: &RunEvent| match event {
                RunEvent::Progress(p) => p.done.to_string(),
                _ => "end".to_owned(),
            };
            Sse::new(stream::iter(events)).ids(step).into_answer()
        }));
        setup.route(Route::get("/quiet", |_| async {
            Sse::new(stream::pending::<u32>())
                .keep_alive(Duration::from_millis(20))
                .timeout(Duration::from_millis(70))
                .into_answer()
        }));
        setup.route(Route::get("/broken", |_| async {
            Answer::streamed(200, "text/plain", stream::iter(broken()))
        }));
    }
}

fn app() -> Application {
    Application::new("Streams", "1").with(Streams)
}

async fn served(schema: &str) -> Option<(Application, AppState)> {
    let app = app();
    let db = zeste::testing::fresh_schema(&app, schema).await?;
    let state = app.state(db);
    Some((app, state))
}

#[tokio::test]
async fn axum_sends_the_pieces_as_they_come() {
    let Some((app, state)) = served("streamed_axum").await else {
        return;
    };
    let get = |path: &str| {
        axum::http::Request::builder()
            .uri(path)
            .body(Body::empty())
            .unwrap()
    };
    let res = app
        .router(state.clone())
        .oneshot(get("/numbers"))
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(res.headers()["content-type"], "text/plain");
    // No length: the body is sent chunked.
    assert!(res.headers().get("content-length").is_none());
    let mut body = res.into_body();
    let mut frames = Vec::new();
    while let Some(frame) = body.frame().await {
        frames.push(frame.unwrap().into_data().unwrap());
    }
    assert_eq!(frames, ["one\n", "two\n", "three\n"]);
    // A known length: said, not chunked.
    let res = app
        .router(state.clone())
        .oneshot(get("/sized"))
        .await
        .unwrap();
    assert_eq!(res.headers()["content-length"], "14");
    let body = res.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(body, "one\ntwo\nthree\n");
    // The error ends the body: the client sees it cut.
    let res = app
        .router(state.clone())
        .oneshot(get("/broken"))
        .await
        .unwrap();
    assert!(res.into_body().collect().await.is_err());
    // Events: `retry:` first, then each event with its id, a piece each.
    let res = app
        .router(state.clone())
        .oneshot(get("/ids"))
        .await
        .unwrap();
    assert_eq!(res.headers()["content-type"], "text/event-stream");
    let mut body = res.into_body();
    let mut frames = Vec::new();
    while let Some(frame) = body.frame().await {
        frames.push(frame.unwrap().into_data().unwrap());
    }
    assert_eq!(
        frames,
        [
            "retry: 2500\n\n",
            "id: 1\ndata: 1\n\n",
            "data: 2\n\n",
            "id: 3\ndata: 3\n\n"
        ]
    );
    let res = app.router(state).oneshot(get("/run")).await.unwrap();
    let body = res.into_body().collect().await.unwrap().to_bytes();
    assert!(body.starts_with(b"event: progress\nid: 1\ndata: {\"done\":1}\n\n"));
}

#[actix_web::test]
async fn actix_sends_the_pieces_as_they_come() {
    use actix_web::{App, test, web};
    let Some((app, state)) = served("streamed_actix").await else {
        return;
    };
    let service = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(|cfg| app.configure(cfg)),
    )
    .await;
    let request = test::TestRequest::get().uri("/numbers").to_request();
    let res = test::call_service(&service, request).await;
    assert_eq!(res.status().as_u16(), 200);
    assert!(res.headers().get("content-length").is_none());
    let body = actix_web::body::to_bytes(res.into_body()).await;
    assert_eq!(body.ok().unwrap(), "one\ntwo\nthree\n");
    let request = test::TestRequest::get().uri("/sized").to_request();
    let res = test::call_service(&service, request).await;
    let body = res.into_body();
    assert_eq!(
        actix_web::body::MessageBody::size(&body),
        actix_web::body::BodySize::Sized(14)
    );
    assert_eq!(
        actix_web::body::to_bytes(body).await.ok().unwrap(),
        "one\ntwo\nthree\n"
    );
    let request = test::TestRequest::get().uri("/broken").to_request();
    let res = test::call_service(&service, request).await;
    assert!(actix_web::body::to_bytes(res.into_body()).await.is_err());
}

#[tokio::test]
async fn the_test_client_reads_the_pieces() {
    let Some((app, state)) = served("streamed_client").await else {
        return;
    };
    let client = Client::new(&app, &state.db);
    let answer = client.get("/numbers").unchecked().await;
    assert!(answer.is_streamed());
    assert_eq!(answer.text(), "one\ntwo\nthree\n");
    assert_eq!(answer.chunks(), [&b"one\n"[..], b"two\n", b"three\n"]);
    assert_eq!(answer.cut_short(), None);
    let broken = client.get("/broken").unchecked().await;
    assert_eq!(broken.text(), "half");
    assert_eq!(broken.cut_short(), Some("the database went away"));
    // A body that is not streamed is one piece.
    let status = client.get("/missing").unchecked().await;
    assert!(!status.is_streamed());
    assert_eq!(status.chunks().len(), 1);
}

#[tokio::test]
async fn server_sent_events() {
    let Some((app, state)) = served("streamed_sse").await else {
        return;
    };
    let client = Client::new(&app, &state.db);
    // Named events, ended at the first `until` accepts, sent.
    let events = client.get("/events").unchecked().await;
    assert_eq!(events.header("content-type"), Some("text/event-stream"));
    assert_eq!(
        events.text(),
        "event: n\ndata: 1\n\nevent: n\ndata: 2\n\nevent: n\ndata: 3\n\n"
    );
    // Ids and the reconnection delay.
    let ids = client.get("/ids").unchecked().await;
    assert_eq!(
        ids.text(),
        "retry: 2500\n\nid: 1\ndata: 1\n\ndata: 2\n\nid: 3\ndata: 3\n\n"
    );
    // An enum of events: each its name, its value alone the data.
    let run = client.get("/run").unchecked().await;
    assert_eq!(
        run.text(),
        "event: progress\nid: 1\ndata: {\"done\":1}\n\n\
         event: line\nid: end\ndata: \"a line\"\n\n\
         event: finished\nid: end\ndata: null\n\n"
    );
    // No event: a comment now and then, until the timeout.
    let quiet = client.get("/quiet").unchecked().await;
    let text = quiet.text();
    assert!(text.starts_with(": keep-alive\n\n"), "{text}");
    assert!(text.matches(": keep-alive").count() >= 2, "{text}");
}
