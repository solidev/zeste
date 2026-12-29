//! The behaviours, and the search's modes.

use super::*;

#[zeste::test(seed = "../../seed.sql")]
async fn behaviours(t: Test) {
    let db = t.db.clone();
    let app = sample::app();
    let state = app.state(db);
    let json = |bytes: Vec<u8>| serde_json::from_slice::<Value>(&bytes).unwrap();

    // Tracking and Content on a creation.
    let (status, _, body) = send(
        &app,
        &state,
        "POST",
        "/lines",
        Some(serde_json::json!({ "code": "L1", "name": "Atlantique",
            "content_src": "# Atlantique\n\nFrom *Paris* to | Brest |\n--- | ---\nyes | no" })),
    )
    .await;
    let line = json(body);
    assert_eq!(status, 201, "{line}");
    let html = line["content_html"].as_str().unwrap();
    assert!(
        html.contains("<h1>Atlantique</h1>") && html.contains("<em>Paris</em>"),
        "{html}"
    );
    assert!(html.contains("<table>"), "tables: {html}");
    let (created, updated) = (line["created"].clone(), line["updated"].clone());
    assert!(created.is_string() && created == updated);
    assert_eq!(line["flags"], serde_json::json!([]));
    let id = line["id"].as_i64().unwrap();

    // A change: updated moves, created does not; html follows the source.
    let (_, _, body) = send(
        &app,
        &state,
        "PATCH",
        &format!("/lines/{id}"),
        Some(serde_json::json!({ "content_src": "**fast**" })),
    )
    .await;
    let line = json(body);
    assert_eq!(line["content_html"], "<p><strong>fast</strong></p>\n");
    assert_eq!(line["created"], created);
    assert_ne!(line["updated"], updated);
    // A change that does not touch the source keeps the html.
    let (_, _, body) = send(
        &app,
        &state,
        "PATCH",
        &format!("/lines/{id}"),
        Some(serde_json::json!({ "name": "Atlantic" })),
    )
    .await;
    assert_eq!(json(body)["content_html"], "<p><strong>fast</strong></p>\n");
    // Raw HTML in the source is not kept.
    let (_, _, body) = send(
        &app,
        &state,
        "PATCH",
        &format!("/lines/{id}"),
        Some(serde_json::json!({ "content_src": "<script>x()</script>" })),
    )
    .await;
    assert!(
        !json(body)["content_html"]
            .as_str()
            .unwrap()
            .contains("<script>")
    );

    // Flags: actions, a filter, counts.
    send(
        &app,
        &state,
        "POST",
        "/lines",
        Some(serde_json::json!({ "code": "L2", "name": "Sud" })),
    )
    .await;
    let (status, _, body) = send(
        &app,
        &state,
        "POST",
        &format!("/lines/{id}/add_flag"),
        Some(serde_json::json!({ "flags": ["night", "fast"] })),
    )
    .await;
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    // The answer is the flags, as a real Django application's; in the order they were added.
    assert_eq!(
        json(body),
        serde_json::json!({ "flags": ["night", "fast"] })
    );
    let (_, _, body) = send(
        &app,
        &state,
        "POST",
        &format!("/lines/{id}/add_flag"),
        Some(serde_json::json!({ "flags": ["fast", "slow", "slow"] })),
    )
    .await;
    assert_eq!(
        json(body)["flags"],
        serde_json::json!(["night", "fast", "slow"]),
        "a flag is there once, a new one at the end"
    );
    let (_, _, body) = send(
        &app,
        &state,
        "POST",
        &format!("/lines/{id}/remove_flag"),
        Some(serde_json::json!({ "flags": ["night", "slow"] })),
    )
    .await;
    assert_eq!(json(body)["flags"], serde_json::json!(["fast"]));
    // A flag the line does not have: no error (that Django application answers a 500).
    let (status, _, body) = send(
        &app,
        &state,
        "POST",
        &format!("/lines/{id}/remove_flag"),
        Some(serde_json::json!({ "flag": "absent" })),
    )
    .await;
    assert_eq!(
        (status, json(body)),
        (200, serde_json::json!({ "flags": ["fast"] }))
    );
    let (status, _, _) = send(
        &app,
        &state,
        "POST",
        &format!("/lines/{id}/add_flag"),
        Some(serde_json::json!({})),
    )
    .await;
    assert_eq!(status, 400, "no flag sent");
    let (status, _, _) = send(
        &app,
        &state,
        "POST",
        &format!("/lines/{id}/add_flag"),
        Some(serde_json::json!({ "flag": 3 })),
    )
    .await;
    assert_eq!(status, 400);
    let (_, _, body) = send(&app, &state, "GET", "/lines?flags=fast", None).await;
    let codes: Vec<Value> = json(body)["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["code"].clone())
        .collect();
    assert_eq!(codes, vec![serde_json::json!("L1")]);
    let (_, _, body) = send(&app, &state, "GET", "/lines?flags=fast,night", None).await;
    assert_eq!(json(body)["results"], serde_json::json!([]));
    // Anyone may count them; only the staff may set them.
    // `[{flag, count}]`, as the Django application's (the most frequent first, then by name).
    let (status, _, body) = request(&app, &state, None, "GET", "/lines/get_flags", None, &[]).await;
    assert_eq!(
        (status, json(body)),
        (200, serde_json::json!([{ "flag": "fast", "count": 1 }]))
    );
    let (status, _, _) = request(
        &app,
        &state,
        Some("alice-token"),
        "POST",
        &format!("/lines/{id}/add_flag"),
        Some(serde_json::json!({ "flag": "x" })),
        &[],
    )
    .await;
    assert_eq!(status, 403);
}

/// `Flags<LineFlags>`: the flags whose prefix `LineFlags` hides
/// (`check:`) are on the line and filtered by, but left out of
/// `get_flags`' counts, unless the request says `?full_flags`.
#[zeste::test(seed = "../../seed.sql")]
async fn hidden_flags(t: Test) {
    let db = t.db.clone();
    let app = sample::app();
    let state = app.state(db);
    let json = |bytes: Vec<u8>| serde_json::from_slice::<Value>(&bytes).unwrap();
    let (_, _, body) = send(
        &app,
        &state,
        "POST",
        "/lines",
        Some(serde_json::json!({ "code": "L1", "name": "Atlantique" })),
    )
    .await;
    let id = json(body)["id"].as_i64().unwrap();
    let (_, _, body) = send(
        &app,
        &state,
        "POST",
        &format!("/lines/{id}/add_flag"),
        Some(serde_json::json!({ "flags": ["fast", "check:late", "check:full"] })),
    )
    .await;
    assert_eq!(
        json(body)["flags"],
        serde_json::json!(["fast", "check:late", "check:full"]),
        "a hidden flag is on the object"
    );
    let (_, _, body) = send(&app, &state, "GET", "/lines?flags=check:late", None).await;
    assert_eq!(json(body)["results"].as_array().unwrap().len(), 1);
    let counts = |query: &'static str| {
        let (app, state) = (&app, &state);
        async move {
            let (status, _, body) = request(app, state, None, "GET", query, None, &[]).await;
            assert_eq!(status, 200);
            json(body)
        }
    };
    assert_eq!(
        counts("/lines/get_flags").await,
        serde_json::json!([{ "flag": "fast", "count": 1 }])
    );
    // Present, whatever its value: every flag (by name, at the same count).
    for query in [
        "/lines/get_flags?full_flags",
        "/lines/get_flags?full_flags=0",
    ] {
        assert_eq!(
            counts(query).await,
            serde_json::json!([
                { "flag": "check:full", "count": 1 },
                { "flag": "check:late", "count": 1 },
                { "flag": "fast", "count": 1 }
            ]),
            "{query}"
        );
    }
}

/// What the line's behaviours need but do not write, its input writes
/// (`#[zeste::input]` offers them): the flags sent on a creation, as
/// DRF's `"__all__"`; what they write (`content_html`, `created`) is the
/// behaviours', whatever was sent.
#[zeste::test(seed = "../../seed.sql")]
async fn flags_sent_on_a_creation(t: Test) {
    let db = t.db.clone();
    let app = sample::app();
    let state = app.state(db);
    let (status, _, body) = send(
        &app,
        &state,
        "POST",
        "/lines",
        Some(serde_json::json!({ "code": "L1", "name": "Atlantique",
            "flags": ["fast", "night"], "content_src": "*a*",
            "content_html": "<b>sent</b>", "created": "2001-01-01T00:00:00Z" })),
    )
    .await;
    let line = serde_json::from_slice::<Value>(&body).unwrap();
    assert_eq!(status, 201, "{line}");
    assert_eq!(line["flags"], serde_json::json!(["fast", "night"]));
    assert_eq!(line["content_html"], "<p><em>a</em></p>\n");
    assert_ne!(line["created"], "2001-01-01T00:00:00Z");
}

/// The search modes that are not the stations': a regular expression, and
/// full text whatever the accents.
#[zeste::test(seed = "../../seed.sql")]
async fn search_modes(t: Test) {
    let db = t.db.clone();
    let app = sample::bare_app();
    let state = app.state(db);
    let json = |bytes: Vec<u8>| serde_json::from_slice::<Value>(&bytes).unwrap();
    for (code, text) in [
        ("L12", "Les trains de l'été, vers la mer"),
        ("L7", "Un train de nuit"),
        ("X1", "Le marché de Noël"),
    ] {
        let (status, _, _) = send(
            &app,
            &state,
            "POST",
            "/lines",
            Some(serde_json::json!({ "code": code, "name": code, "content_src": text })),
        )
        .await;
        assert_eq!(status, 201);
    }
    let codes = |body: Value| -> Vec<String> {
        body["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l["code"].as_str().unwrap().to_owned())
            .collect()
    };
    let search = |q: &str| {
        format!(
            "/lines?search={}",
            q.replace(' ', "%20")
                .replace('^', "%5E")
                .replace('$', "%24")
                .replace('[', "%5B")
                .replace(']', "%5D")
                .replace('+', "%2B")
                .replace('"', "%22")
        )
    };
    let (_, _, body) = send(&app, &state, "GET", &search("^L[0-9]+$"), None).await;
    assert_eq!(codes(json(body)), ["L12", "L7"]);
    // Without accents, the words of a text with them; with, those without.
    let (_, _, body) = send(&app, &state, "GET", &search("ete"), None).await;
    assert_eq!(codes(json(body)), ["L12"]);
    let (_, _, body) = send(&app, &state, "GET", &search("noel marche"), None).await;
    assert_eq!(codes(json(body)), ["X1"]);
    // A quoted phrase is one term.
    let (_, _, body) = send(&app, &state, "GET", &search("\"train de nuit\""), None).await;
    assert_eq!(codes(json(body)), ["L7"]);
    // A regular expression the database cannot read: the client's mistake.
    let (status, _, body) = send(&app, &state, "GET", &search("("), None).await;
    let body = json(body);
    assert_eq!(status, 400, "{body}");
    assert!(
        body["detail"]
            .as_str()
            .unwrap()
            .starts_with("Invalid regular expression"),
        "{body}"
    );
}
