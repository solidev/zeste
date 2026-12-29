//! The cache: kept, stale, by mode, in Redis; ETags with and without it,
//! cached actions.

use super::*;

/// What the cache said of an answer.
fn cache_state(headers: &[(String, String)]) -> &str {
    header(headers, "x-zeste-cache").unwrap_or("")
}

#[zeste::test(seed = "../../seed.sql")]
async fn cache(t: Test) {
    let db = t.db.clone();
    let app = sample::app();
    let state = app.state(db.clone());
    let get = |token: Option<&'static str>, uri: &'static str| {
        let (app, state) = (&app, &state);
        async move { request(app, state, token, "GET", uri, None, &[]).await }
    };

    // Kept, then sent again.
    let (status, headers, first) = get(None, "/stations?ordering=name").await;
    assert_eq!((status, cache_state(&headers)), (200, "miss"));
    let etag = header(&headers, "etag").unwrap().to_owned();
    assert_eq!(
        header(&headers, "cache-control"),
        Some("no-cache, must-revalidate")
    );
    assert_eq!(
        header(&headers, "vary"),
        Some("Authorization, Cookie, Accept-Language")
    );
    let (_, headers, again) = get(None, "/stations?ordering=name").await;
    assert_eq!((cache_state(&headers), again), ("hit", first.clone()));
    // The same parameters in another order are the same answer.
    let (_, headers, _) = get(None, "/stations?ordering=name&page=1").await;
    assert_eq!(cache_state(&headers), "miss");
    let (_, headers, _) = get(None, "/stations?page=1&ordering=name").await;
    assert_eq!(cache_state(&headers), "hit");

    // The client that has it gets a 304, with no body.
    let (status, headers, body) = request(
        &app,
        &state,
        None,
        "GET",
        "/stations?ordering=name",
        None,
        &[("if-none-match", etag.as_str())],
    )
    .await;
    assert_eq!((status, body.len()), (304, 0));
    assert_eq!(header(&headers, "etag"), Some(etag.as_str()));

    // Per user: the superuser is not sent what the anonymous were.
    let (_, headers, _) = get(Some("root-token"), "/stations?ordering=name").await;
    assert_eq!(cache_state(&headers), "miss");

    // A write through the resource makes it stale, before its answer.
    let (status, _, _) = send(
        &app,
        &state,
        "PATCH",
        "/stations/1",
        Some(serde_json::json!({ "name": "Gare renamed" })),
    )
    .await;
    assert_eq!(status, 200);
    let (_, headers, body) = get(None, "/stations?ordering=name").await;
    assert_eq!(cache_state(&headers), "miss");
    assert!(String::from_utf8_lossy(&body).contains("Gare renamed"));
    let (status, _, _) = request(
        &app,
        &state,
        None,
        "GET",
        "/stations?ordering=name",
        None,
        &[("if-none-match", etag.as_str())],
    )
    .await;
    assert_eq!(status, 200, "the old ETag is not fresh any more");

    // So does a write to a table it nests (the regions), by any code…
    get(None, "/stations/1").await;
    assert_eq!(cache_state(&get(None, "/stations/1").await.1), "hit");
    use sample::network::Region;
    use zeste::prelude::Update;
    db.execute(
        &Update::<Region>::new()
            .set(Region::name(), "Renamed")
            .filter(Region::id().eq(zeste::db::Id::new(1))),
    )
    .await
    .unwrap();
    // (the raise is done by a task: let it run)
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    assert_eq!(cache_state(&get(None, "/stations/1").await.1), "miss");

    // …but not one that is rolled back.
    let tx = db.begin().await.unwrap();
    tx.db()
        .execute(
            &Update::<Region>::new()
                .set(Region::name(), "Not kept")
                .filter(Region::id().eq(zeste::db::Id::new(1))),
        )
        .await
        .unwrap();
    tx.rollback().await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    assert_eq!(cache_state(&get(None, "/stations/1").await.1), "hit");

    // A resource that says so on itself: the trains, per rule. Two users
    // the same rule lets in share an entry.
    let (_, headers, _) = get(Some("alice-token"), "/trains").await;
    assert_eq!(cache_state(&headers), "miss");
    let (_, headers, _) = get(Some("bob-token"), "/trains").await;
    assert_eq!(cache_state(&headers), "hit");
    let (_, headers, _) = get(Some("staff-token"), "/trains").await;
    assert_eq!(cache_state(&headers), "miss", "another rule");
    // A refused request is not kept.
    let (status, headers, _) = get(None, "/trains").await;
    assert_eq!((status, cache_state(&headers)), (401, ""));

    // Per user, with their rights: alice taken out of a group is not sent
    // what she was kept, though no table the answer read was written.
    let (_, headers, _) = get(Some("alice-token"), "/stations?ordering=name").await;
    assert_eq!(cache_state(&headers), "miss");
    let (_, headers, _) = get(Some("alice-token"), "/stations?ordering=name").await;
    assert_eq!(cache_state(&headers), "hit");
    db.execute_sql("DELETE FROM accounts_user_groups WHERE user_id = 3", &[])
        .await
        .unwrap();
    let (_, headers, _) = get(Some("alice-token"), "/stations?ordering=name").await;
    assert_eq!(cache_state(&headers), "miss", "her groups changed");

    // The store, for code.
    let cache = state.services.get::<zeste::cache::Cache>().unwrap();
    let made = cache
        .get_or_set("answer", std::time::Duration::from_secs(5), async || {
            Ok::<_, ()>(42)
        })
        .await
        .unwrap();
    let kept = cache
        .get_or_set("answer", std::time::Duration::from_secs(5), async || {
            Ok::<_, ()>(0)
        })
        .await
        .unwrap();
    assert_eq!((made, kept), (42, 42));
    // Every answer made stale at once.
    cache.clear().await;
    assert_eq!(cache_state(&get(None, "/stations/1").await.1), "miss");

    // A count of the journeys, an annotation through a relation: a write
    // to the journeys makes it stale, though the station is not written.
    let counted = "/stations?fields=id,departures_count";
    assert_eq!(cache_state(&get(None, counted).await.1), "miss");
    assert_eq!(cache_state(&get(None, counted).await.1), "hit");
    use timetable_models::Journey;
    state
        .db
        .execute(
            &Update::<Journey>::new()
                .set(Journey::status(), "planned".to_owned())
                .filter(Journey::id().eq(zeste::db::Id::new(1))),
        )
        .await
        .unwrap();
    // (the raise is done by a task: let it run)
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    assert_eq!(cache_state(&get(None, counted).await.1), "miss");
    // The tables the selection reads.
    let fields = zeste::api::fields::FieldSet::from_params(
        <network_api::stations::StationOut as zeste::api::Serializer>::FIELDS,
        <network_api::stations::StationOut as zeste::api::Serializer>::ALIASES,
        &zeste::api::QueryParams::parse("fields=id,departures_count,region_path"),
        zeste::api::fields::UnknownFields::Ignore,
        None,
    )
    .unwrap();
    let tables =
        <network_api::stations::StationOut as zeste::api::Serializer>::tables_for(&fields).unwrap();
    assert!(
        ["network_station", "timetable_journey", "network_region"]
            .iter()
            .all(|t| tables.contains(t)),
        "{tables:?}"
    );
}

/// The same, with the store in Redis, when ZESTE_TEST_REDIS_URL names one
/// (`docker compose up -d redis`: redis://127.0.0.1:56379).
#[zeste::test(seed = "../../seed.sql")]
async fn cache_in_redis(t: Test) {
    let Ok(url) = std::env::var("ZESTE_TEST_REDIS_URL") else {
        return;
    };
    let db = t.db.clone();
    // Each run its own keys.
    let prefix = format!("zeste-test-{}:", std::process::id());
    let cache = || {
        zeste::cache::Cache::redis(&url)
            .unwrap()
            .prefix(&prefix)
            .resource::<sample::api::network::stations::StationResource>(
            std::time::Duration::from_secs(60),
        )
    };
    // Two processes: two applications sharing the store.
    let (one, two) = (
        sample::bare_app().with(cache()),
        sample::bare_app().with(cache()),
    );
    let (state_one, state_two) = (one.state(db.clone()), two.state(db.clone()));
    let (_, headers, _) = request(&one, &state_one, None, "GET", "/stations/1", None, &[]).await;
    assert_eq!(cache_state(&headers), "miss");
    let (_, headers, _) = request(&two, &state_two, None, "GET", "/stations/1", None, &[]).await;
    assert_eq!(cache_state(&headers), "hit", "kept by the other");
    // A write in one is seen by the other.
    send(
        &one,
        &state_one,
        "PATCH",
        "/stations/1",
        Some(serde_json::json!({ "name": "Shared" })),
    )
    .await;
    let (_, headers, body) = request(&two, &state_two, None, "GET", "/stations/1", None, &[]).await;
    assert_eq!(cache_state(&headers), "miss");
    assert!(String::from_utf8_lossy(&body).contains("Shared"));
}

#[zeste::test(seed = "../../seed.sql")]
async fn etags_without_a_cache(t: Test) {
    let db = t.db.clone();
    let app = sample::bare_app().with(zeste::cache::ETags);
    let state = app.state(db);
    let (status, headers, _) = request(&app, &state, None, "GET", "/stations/1", None, &[]).await;
    assert_eq!(status, 200);
    let etag = header(&headers, "etag").unwrap().to_owned();
    assert_eq!(header(&headers, "x-zeste-cache"), None);
    let (status, _, body) = request(
        &app,
        &state,
        None,
        "GET",
        "/stations/1",
        None,
        &[("if-none-match", &etag)],
    )
    .await;
    assert_eq!((status, body.len()), (304, 0));
    let (status, _, _) = request(
        &app,
        &state,
        None,
        "GET",
        "/stations/2",
        None,
        &[("if-none-match", &etag)],
    )
    .await;
    assert_eq!(status, 200);
}

/// A GET action that says `cached` is kept as a list is; one that does not
/// is never kept. And a request may ask for a fresh answer.
#[zeste::test(seed = "../../seed.sql")]
async fn cached_actions_and_fresh_answers(t: Test) {
    let db = t.db.clone();
    let app = sample::app();
    let state = app.state(db);
    let get = |uri: &'static str, headers: &'static [(&'static str, &'static str)]| {
        let (app, state) = (&app, &state);
        async move { request(app, state, None, "GET", uri, None, headers).await }
    };

    // `count` says `cached`: kept, sent again, a 304 for who has it.
    let (status, headers, first) = get("/stations/count", &[]).await;
    assert_eq!((status, cache_state(&headers)), (200, "miss"));
    let etag = header(&headers, "etag").unwrap().to_owned();
    let (_, headers, again) = get("/stations/count", &[]).await;
    assert_eq!((cache_state(&headers), again), ("hit", first.clone()));
    let (status, _, body) = request(
        &app,
        &state,
        None,
        "GET",
        "/stations/count",
        None,
        &[("if-none-match", etag.as_str())],
    )
    .await;
    assert_eq!((status, body.len()), (304, 0));
    // Not the list's answer: the same path and parameters, another key.
    let (_, headers, _) = get("/stations", &[]).await;
    assert_eq!(cache_state(&headers), "miss");
    // A write to a station makes it stale.
    let (status, _, _) = send(
        &app,
        &state,
        "PATCH",
        "/stations/1",
        Some(serde_json::json!({ "name": "Gare again" })),
    )
    .await;
    assert_eq!(status, 200);
    let (_, headers, _) = get("/stations/count", &[]).await;
    assert_eq!(cache_state(&headers), "miss");

    // `clock` does not: never kept, nor tagged.
    let (status, headers, _) = get("/stations/clock", &[]).await;
    assert_eq!(status, 200);
    assert_eq!(
        (cache_state(&headers), header(&headers, "etag")),
        ("", None)
    );

    // A fresh answer: read from the database, and kept in place of the
    // old one, so the next plain request gets it.
    for (uri, headers) in [
        ("/stations/count?no_cache=1", &[][..]),
        ("/stations/count?nocache=1", &[][..]),
        ("/stations/count", &[("cache-control", "no-cache")][..]),
        ("/stations/count", &[("pragma", "no-cache")][..]),
    ] {
        let (status, answered, _) = request(&app, &state, None, "GET", uri, None, headers).await;
        assert_eq!(
            (status, cache_state(&answered)),
            (200, "refresh"),
            "{uri} {headers:?}"
        );
    }
    let (_, headers, _) = get("/stations/count", &[]).await;
    assert_eq!(cache_state(&headers), "hit");
    // On a list too; the parameter is not part of the key, and its
    // answer is the same.
    let (_, headers, fresh) = get("/stations?ordering=name&no_cache=yes", &[]).await;
    assert_eq!(cache_state(&headers), "refresh");
    let (_, headers, plain) = get("/stations?ordering=name", &[]).await;
    assert_eq!((cache_state(&headers), plain), ("hit", fresh));
    // Empty is not asked.
    let (_, headers, _) = get("/stations?ordering=name&no_cache=", &[]).await;
    assert_eq!(cache_state(&headers), "hit");
}

/// `ETags` alone tags a `cached` action, not another one.
#[zeste::test(seed = "../../seed.sql")]
async fn etags_on_cached_actions(t: Test) {
    let db = t.db.clone();
    let app = sample::bare_app().with(zeste::cache::ETags);
    let state = app.state(db);
    let (status, headers, _) =
        request(&app, &state, None, "GET", "/stations/count", None, &[]).await;
    assert_eq!(status, 200);
    let etag = header(&headers, "etag").unwrap().to_owned();
    let (status, _, _) = request(
        &app,
        &state,
        None,
        "GET",
        "/stations/count",
        None,
        &[("if-none-match", &etag)],
    )
    .await;
    assert_eq!(status, 304);
    let (_, headers, _) = request(&app, &state, None, "GET", "/stations/clock", None, &[]).await;
    assert_eq!(header(&headers, "etag"), None);
}
