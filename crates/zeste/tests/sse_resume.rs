//! A stream of server-sent events resumed (`LastEventId`): the action is
//! given the `Last-Event-ID` the browser sends when it connects again, and
//! starts from there; each event named by its variant (`SseEvents`), its
//! id from `Sse::ids`. Over axum and the tests' client.
#![cfg(all(feature = "testing", feature = "axum"))]

use futures_util::stream;
use zeste::api::{ApiError, LastEventId, Sse};
use zeste::testing::Client;
use zeste::{Application, SseEvents, View, actions};

/// A run's progress: the step reached.
#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize, zeste::JsonSchema)]
pub struct Progress {
    pub step: u32,
}

/// What a run tells, each event named; read back as it is written (what
/// a subscriber of a topic does, `ctx.events::<RunEvent>(..)`).
#[derive(Debug, PartialEq, SseEvents, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunEvent {
    Progress(Progress),
    Done,
}

impl RunEvent {
    /// Its id: the step reached, `done` at the end.
    fn id(&self) -> String {
        match self {
            RunEvent::Progress(progress) => progress.step.to_string(),
            RunEvent::Done => "done".to_owned(),
        }
    }
}

#[derive(View)]
#[view(path = "run")]
#[rule(anyone)]
pub struct Run;

#[actions]
impl Run {
    /// The steps of a run of three, from the one after the last the
    /// browser received.
    #[action(GET, sse)]
    pub async fn events(last: LastEventId) -> Result<Sse<RunEvent>, ApiError> {
        let since = last.0.and_then(|id| id.parse::<u32>().ok()).unwrap_or(0);
        let steps = (since + 1..=3).map(|step| RunEvent::Progress(Progress { step }));
        let events = steps.chain([RunEvent::Done]);
        Ok(Sse::new(stream::iter(events)).ids(RunEvent::id))
    }
}

fn app() -> Application {
    Application::new("Runs", "1").api(zeste::api::Api::new("runs").view::<Run>())
}

/// The frame of a step.
fn step(n: u32) -> String {
    format!("event: progress\nid: {n}\ndata: {{\"step\":{n}}}\n\n")
}

const DONE: &str = "event: done\nid: done\ndata: null\n\n";

#[test]
fn an_event_is_read_back_as_it_is_written() {
    for event in [RunEvent::Progress(Progress { step: 2 }), RunEvent::Done] {
        let written = serde_json::to_string(&event).unwrap();
        assert_eq!(serde_json::from_str::<RunEvent>(&written).unwrap(), event);
    }
    let written = serde_json::to_string(&RunEvent::Done).unwrap();
    assert_eq!(written, "\"done\"");
}

#[tokio::test]
async fn the_client_resumes_a_stream() {
    let app = app();
    let Some(db) = zeste::testing::fresh_schema(&app, "sse_resume_client").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let first = client.get("/run/events").await;
    assert_eq!(
        first.text(),
        format!("{}{}{}{DONE}", step(1), step(2), step(3))
    );
    let resumed = client.header("last-event-id", "2").get("/run/events").await;
    assert_eq!(resumed.text(), format!("{}{DONE}", step(3)));
}

#[tokio::test]
async fn axum_gives_the_action_its_last_event_id() {
    use axum::body::Body;
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let app = app();
    let Some(db) = zeste::testing::fresh_schema(&app, "sse_resume_axum").await else {
        return;
    };
    let request = axum::http::Request::get("/run/events")
        .header("Last-Event-ID", "1")
        .body(Body::empty())
        .unwrap();
    let res = app.router(app.state(db)).oneshot(request).await.unwrap();
    assert_eq!(res.headers()["content-type"], "text/event-stream");
    let body = res.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(body, format!("{}{}{DONE}", step(2), step(3)));
}
