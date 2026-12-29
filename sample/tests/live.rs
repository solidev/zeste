//! A journey pushed to the browser as it changes (`GET /journeys/{id}/live`,
//! server-sent events): its rules and its object checked before the
//! stream, a delay and the departure signal received as events, the
//! stream ended by the departure; the OpenAPI document's
//! `text/event-stream`. In a schema of its own: what a test's transaction
//! notifies is never sent (it never commits).

use std::time::Duration;

use sample::api::timetable::journeys::JourneyResource;
use serde_json::{Value, json};
use zeste::testing::Test;

/// The events of a stream: each `event:` name and its `data:` as JSON.
fn events(text: &str) -> Vec<(String, Value)> {
    text.split("\n\n")
        .filter_map(|frame| {
            let name = frame.lines().find_map(|l| l.strip_prefix("event: "))?;
            let data = frame.lines().find_map(|l| l.strip_prefix("data: "))?;
            Some((name.to_owned(), serde_json::from_str(data).ok()?))
        })
        .collect()
}

#[zeste::test(schema, seed = "../seed.sql")]
async fn a_journey_pushed_as_it_changes(t: Test) {
    // The rules first: an anonymous request has no stream.
    let anonymous = t.client();
    let refused = anonymous
        .action::<JourneyResource>("live")
        .on(1)
        .send()
        .await;
    refused.assert_status(401);
    let stella = t.user("stella").staff().create().await;
    let staff = t.client().as_user(&stella);
    let missing = staff.action::<JourneyResource>("live").on(999).send().await;
    missing.assert_status(404);

    // A driver delays the journey, then the signal says it left.
    let writer = staff.clone();
    let changes = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let delayed = writer
            .action::<JourneyResource>("delay")
            .on(1)
            .json(&json!({ "minutes": 5 }))
            .await;
        delayed.assert_status(200);
        let left = writer
            .post("/signals/departed")
            .json(&json!({ "journey": "J100" }))
            .await;
        left.assert_status(200);
    });
    // Read until the stream ends: at the departure.
    let live = staff.action::<JourneyResource>("live").on(1).send().await;
    changes.await.unwrap();
    live.assert_status(200);
    assert!(live.is_streamed());
    assert_eq!(live.header("content-type"), Some("text/event-stream"));
    assert_eq!(live.header("cache-control"), Some("no-cache"));
    let events = events(&live.text());
    let statuses: Vec<(&str, &str, &str)> = events
        .iter()
        .map(|(name, data)| {
            (
                name.as_str(),
                data["status"].as_str().unwrap(),
                data["departs_at"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        statuses,
        [
            ("moved", "planned", "2030-05-01T08:05:00Z"),
            ("left", "running", "2030-05-01T08:05:00Z"),
        ],
        "{}",
        live.text()
    );
}

#[test]
fn the_document_says_an_event_stream() {
    let document = sample::app().openapi();
    let live = &document["paths"]["/journeys/{id}/live"]["get"]["responses"]["200"]["content"];
    let stream = &live["text/event-stream"];
    assert_eq!(stream["schema"]["type"], "string", "{live}");
    // Each event by its name, its data a component; none of zeste's marks.
    // Two events of one type: their component once in `oneOf`.
    let one_of = &stream["itemSchema"]["oneOf"];
    assert_eq!(
        one_of,
        &json!([{ "$ref": "#/components/schemas/Moved" }]),
        "{live}"
    );
    let operation = &document["paths"]["/journeys/{id}/live"]["get"];
    assert_eq!(
        operation["x-sse-events"],
        json!({ "moved": "Moved", "left": "Moved" })
    );
    assert!(!live.to_string().contains("x-zeste"), "{live}");
}
