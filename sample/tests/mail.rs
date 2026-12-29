//! Mail in the railway: a reservation confirmed by mail, through memory,
//! SMTP (Mailpit, when `ZESTE_TEST_SMTP_URL` names it) and a Mailgun that
//! the test plays, with its events.
#![cfg(feature = "axum")]

use serde_json::{Value, json};
use zeste::mail::{Mailer, Memory, Message};
use zeste::testing::Test;

const TEMPLATES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/templates/mail");

fn mailer(transport: impl zeste::mail::Transport) -> Mailer {
    Mailer::new(transport)
        .from("The railway <noreply@railway.example>")
        .templates_dir(TEMPLATES)
        .unwrap()
}

const SEAT: fn() -> Value = || json!({ "journey": 1, "wagon": 1, "passenger": "00000000-0000-7000-8000-000000000103", "seat": 3 });

// ANCHOR: mail
/// The application's mailer sends to memory in a test: `t.mail()` reads
/// what it sent (Django's `mail.outbox`).
#[zeste::test(seed = "../seed.sql", app = sample::bare_app().with(mailer(Memory::new())))]
async fn a_reservation_is_confirmed_by_mail(t: Test) {
    let reservation = t
        .client()
        .token("bob-token")
        .post("/reservations")
        .json(&SEAT())
        .await;
    let reservation = reservation.assert_status(201).json();
    let code = reservation["code"].as_str().unwrap();

    let outbox = t.mail();
    assert_eq!(outbox.len(), 1);
    let mail = &outbox[0];
    assert_eq!(mail.to, ["bob@railway.example"]);
    assert_eq!(mail.subject, format!("Your reservation {code}"));
    assert!(mail.text.starts_with("Hello bob,"), "{}", mail.text);
    assert!(mail.html.as_deref().unwrap().contains("<b>J100</b>"));
    assert_eq!(
        mail.from.as_deref(),
        Some("The railway <noreply@railway.example>")
    );

    // Recorded in zeste_mail, without its body.
    let rows: Vec<(String, Vec<String>, String, String)> =
        t.db.query_sql(
            "SELECT reference, recipients, subject, status FROM zeste_mail",
            &[],
        )
        .await
        .unwrap();
    let id = reservation["id"].as_str().unwrap().to_owned();
    assert_eq!(
        rows,
        [(
            format!("reservation:{id}"),
            vec!["bob@railway.example".to_owned()],
            format!("Your reservation {code}"),
            "accepted".to_owned()
        )]
    );

    // A user without an address gets none.
    t.client()
        .token("carol-token")
        .post("/reservations")
        .json(&json!({ "journey": 1, "wagon": 1, "passenger": "00000000-0000-7000-8000-000000000103", "seat": 4 }))
        .await
        .assert_status(201);
    assert_eq!(t.mail().len(), 1);
}
// ANCHOR_END: mail

#[zeste::test(seed = "../seed.sql")]
async fn redirected_outside_production(t: Test) {
    let db = t.db.clone();
    let memory = Memory::new();
    let mailer = mailer(memory.clone()).redirect("dev@railway.example");
    let message = Message::new()
        .to("a@example.org")
        .cc("b@example.org")
        .subject("Hi")
        .text("…");
    mailer.send(&db, message).await.unwrap();
    let sent = &memory.outbox()[0];
    assert_eq!(sent.to, ["dev@railway.example"]);
    assert!(sent.cc.is_empty());
    assert_eq!(sent.subject, "[a@example.org, b@example.org] Hi");
    assert!(sent.headers.contains(&(
        "X-Zeste-Original-To".to_owned(),
        "a@example.org, b@example.org".to_owned()
    )));
    // A message without a recipient, or without a sender, is refused.
    assert!(
        mailer
            .send(&db, Message::new().subject("x").text("y"))
            .await
            .is_err()
    );
    assert!(
        Mailer::new(Memory::new())
            .send(
                &db,
                Message::new().to("a@example.org").subject("x").text("y")
            )
            .await
            .is_err()
    );
}

/// Through Mailpit's SMTP, read back by its API.
#[zeste::test(seed = "../seed.sql", app = smtp_app())]
async fn through_smtp(t: Test) {
    let (Ok(_smtp), Ok(api)) = (
        std::env::var("ZESTE_TEST_SMTP_URL"),
        std::env::var("ZESTE_TEST_MAILPIT_URL"),
    ) else {
        return;
    };
    let db = t.db.clone();
    let subject = format!("SMTP test {}", std::process::id());
    let mailer = t.state().services.get::<Mailer>().unwrap().clone();
    let message = Message::new()
        .to("ana@railway.example")
        .subject(&subject)
        .text("plain")
        .html("<p>html</p>")
        .attach("plan.txt", "text/plain", b"the plan".to_vec());
    mailer.send(&db, message).await.unwrap();

    let client = reqwest::Client::new();
    let found: Value = client
        .get(format!(
            "{api}/api/v1/search?query={}",
            subject.replace(' ', "%20")
        ))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let messages = found["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 1, "{found}");
    assert_eq!(messages[0]["Subject"], subject.as_str());
    assert_eq!(messages[0]["Attachments"], 1);
    assert_eq!(messages[0]["To"][0]["Address"], "ana@railway.example");

    // /ready asks the SMTP server.
    let ready = t.client().get("/ready").await;
    assert_eq!(
        ready.assert_status(200).json()["checks"]["mail"]["ok"],
        true
    );
}

/// With the health checks and Mailpit's SMTP (`ZESTE_TEST_SMTP_URL`, or a
/// server that is not there when the test is skipped).
fn smtp_app() -> zeste::Application {
    let url = std::env::var("ZESTE_TEST_SMTP_URL").unwrap_or("smtp://127.0.0.1:1".to_owned());
    sample::bare_app()
        .with(zeste::health::Health::new())
        .with(mailer(zeste::mail::smtp::Smtp::from_url(&url).unwrap()))
}

/// A Mailgun the test plays: what it is sent, then its events.
#[zeste::test(seed = "../seed.sql")]
async fn mailgun_and_its_events(t: Test) {
    let db = t.db.clone();
    // The fake API: keeps the bodies, answers an id.
    let received = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let kept = received.clone();
    let api = axum::Router::new().route(
        "/v3/mg.test/messages",
        axum::routing::post(move |body: axum::body::Bytes| {
            let kept = kept.clone();
            async move {
                kept.lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&body).into_owned());
                axum::Json(json!({ "id": "<2030.42@mg.test>", "message": "Queued. Thank you." }))
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, api).await.unwrap() });

    let transport = zeste::mail::mailgun::Mailgun::from_url(&format!(
        "mailgun://key-1@mg.test?webhook_key=whk&base={base}"
    ))
    .unwrap();
    // An application of the test's own (the API's address is known
    // here), its client on the test's database.
    let app = sample::bare_app().with(mailer(transport));
    let client = zeste::testing::Client::new(&app, &db);
    let reservation = client
        .token("bob-token")
        .post("/reservations")
        .json(&SEAT())
        .await;
    let reservation = reservation.assert_status(201).json();
    let id = reservation["id"].as_str().unwrap().to_owned();
    let body = received.lock().unwrap()[0].clone();
    for part in [
        "name=\"to\"",
        "bob@railway.example",
        "name=\"o:tag\"",
        "reservation",
        "name=\"v:zeste-reference\"",
        &format!("reservation:{id}"),
        "name=\"html\"",
    ] {
        assert!(body.contains(part), "{part} in {body}");
    }
    let status_of = |db: zeste::prelude::Db| async move {
        let rows: Vec<(String, String, Option<String>)> = db
            .query_sql(
                "SELECT message_id, status, CAST(opened_at AS text) FROM zeste_mail",
                &[],
            )
            .await
            .unwrap();
        rows
    };
    assert_eq!(status_of(db.clone()).await[0].0, "2030.42@mg.test");

    // Its events, signed as Mailgun signs them.
    let event = |kind: &str, key: &str| {
        let timestamp = jiff::Timestamp::now().as_second().to_string();
        let token = format!("token-{kind}");
        json!({
            "signature": { "timestamp": timestamp, "token": token, "signature": zeste::mail::mailgun::signature(key, &timestamp, &token) },
            "event-data": {
                "event": kind,
                "timestamp": jiff::Timestamp::now().as_second() as f64,
                "message": { "headers": { "message-id": "2030.42@mg.test" } },
                "user-variables": { "zeste-reference": format!("reservation:{id}") },
            }
        })
    };
    let post = |body: Value| client.post("/mail/events/mailgun").json(&body).send();
    post(event("delivered", "whk")).await.assert_status(200);
    assert_eq!(status_of(db.clone()).await[0].1, "delivered");
    post(event("opened", "whk")).await.assert_status(200);
    // A late `delivered` does not take the status back.
    post(event("delivered", "whk")).await.assert_status(200);
    let (_, status, opened) = status_of(db.clone()).await.remove(0);
    assert_eq!(status, "opened");
    assert!(opened.is_some());
    // An event not signed with the key is refused.
    post(event("clicked", "not-the-key"))
        .await
        .assert_status(406);
    assert_eq!(status_of(db.clone()).await[0].1, "opened");
}
