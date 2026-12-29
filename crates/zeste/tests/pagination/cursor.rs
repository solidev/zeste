//! The cursor: every ordering followed (mixed directions, nulls, previous
//! pages), what it refuses (another ordering, a cursor written by hand),
//! choices, enums and typed keys, the test client following it.

use super::*;

#[tokio::test]
async fn a_cursor_follows_every_ordering() {
    let Some((app, db)) = database("paging_cursor").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let first = get(&client, "/events").await;
    assert_eq!(
        first["parameters"],
        json!({ "cursor": "cursor", "pagesize": "page_size" })
    );
    assert_eq!(first["nav"]["size"], 4);
    assert!(
        first["nav"].get("count").is_none(),
        "a cursor does not count"
    );

    for (query, sql) in [
        // Mixed directions: by day backwards, by name forwards.
        // The key closes the ordering in the direction of its last term.
        ("", "e.day DESC, e.name"),
        ("ordering=day", "e.day"),
        ("ordering=-id", "e.id DESC"),
        // A nullable column, both ways: nulls last ascending, first
        // descending.
        ("ordering=rank", "e.rank"),
        ("ordering=-rank", "e.rank DESC, e.id DESC"),
        ("ordering=rank,-day", "e.rank, e.day DESC, e.id DESC"),
        ("ordering=-rank,day", "e.rank DESC, e.day"),
        // Through a nullable key.
        ("ordering=place,-rank", "p.name, e.rank DESC, e.id DESC"),
        ("ordering=-place", "p.name DESC, e.id DESC"),
        ("ordering=rank&page_size=1", "e.rank"),
        ("ordering=-day&page_size=50", "e.day DESC, e.id DESC"),
        // A time of day (with a fraction of a second), an interval.
        ("ordering=starts", "e.starts"),
        ("ordering=-length,starts", "e.length DESC, e.starts"),
    ] {
        let (forward, backward) = walk(&client, query).await;
        let expected = ordered(&db, sql).await;
        assert_eq!(forward, expected, "?{query}: forward");
        assert_eq!(backward, expected, "?{query}: backward");
    }

    // Filters and search apply as usual: the cursor is only the position.
    let (forward, _) = walk(&client, "ordering=day&search=C").await;
    let expected: Vec<i64> = ordered(&db, "e.day").await;
    let names: Vec<(i64, String)> = db
        .query_sql("SELECT id, name FROM paging_event", &[])
        .await
        .unwrap();
    let expected: Vec<i64> = expected
        .into_iter()
        .filter(|id| names.iter().any(|(i, n)| i == id && n == "event C"))
        .collect();
    assert!(!expected.is_empty());
    assert_eq!(forward, expected);
}

#[tokio::test]
async fn a_cursor_is_refused_with_another_ordering_or_written_by_hand() {
    let Some((app, db)) = database("paging_cursor_refused").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let first = get(&client, "/events?ordering=day").await;
    let next = first["nav"]["next"].as_str().unwrap();

    let other = client
        .get(&format!("/events?ordering=-day&cursor={next}"))
        .send()
        .await;
    assert_eq!(other.status(), 400);
    assert_eq!(
        other.json()["detail"],
        "This cursor was given for the ordering `day`; the request asks for `-day`. Keep the \
         ordering while following the cursors, or start again without `cursor`."
    );

    let not_a_cursor = "`cursor` is not one this list gave: send back a page's `next` or `prev` \
                        as it is, or start again without `cursor`.";
    let encode =
        |json: Value| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(json.to_string());
    for cursor in [
        "abc".to_owned(),
        "%%%".to_owned(),
        // A value of another kind than its column's (a text for a date).
        encode(json!({ "o": "day", "k": "ti", "v": ["tomorrow", 3], "d": "n" })),
        // A date that is not one.
        encode(json!({ "o": "day", "k": "di", "v": ["2026-13-45", 3], "d": "n" })),
        // Too few values.
        encode(json!({ "o": "day", "k": "d", "v": ["2026-12-02"], "d": "n" })),
        // An integer out of a column's range is refused by the driver.
        encode(json!({ "o": "day", "k": "dt", "v": ["2026-12-02", "x"], "d": "n" })),
    ] {
        let answer = client
            .get(&format!("/events?ordering=day&cursor={cursor}"))
            .send()
            .await;
        assert_eq!(answer.status(), 400, "{cursor}: {}", answer.text());
        assert_eq!(answer.json()["detail"], not_a_cursor, "{cursor}");
    }

    // One written by hand that reads: the position it says.
    let forged = encode(json!({ "o": "day", "k": "di", "v": ["2026-12-04", 0], "d": "n" }));
    let page = get(
        &client,
        &format!("/events?ordering=day&cursor={forged}&page_size=50"),
    )
    .await;
    let expected: Vec<i64> = ordered(&db, "e.day")
        .await
        .into_iter()
        .filter(|id| (id % 6) >= 3)
        .collect();
    assert_eq!(ids(&page), expected);
}

#[tokio::test]
async fn a_cursor_follows_choices_enums_and_typed_keys() {
    let Some((app, db)) = parcels("paging_parcels").await else {
        return;
    };
    let client = Client::new(&app, &db);
    for (query, sql) in [
        // Choices: texts, ordered as texts, not as declared.
        ("", "size, id"),
        ("ordering=-size", "size DESC, id DESC"),
        // Nullable choices, both ways, mixed directions.
        ("ordering=wrap", "wrap, id"),
        ("ordering=-wrap,size", "wrap DESC, size, id"),
        // A PostgreSQL enum: ordered as declared (sad, ok, happy).
        ("ordering=mood", "mood, id"),
        ("ordering=-mood", "mood DESC, id DESC"),
        ("ordering=mood,-size", "mood, size DESC, id DESC"),
        // A nullable enum, both ways.
        ("ordering=feel", "feel, id"),
        ("ordering=-feel", "feel DESC, id DESC"),
        (
            "ordering=feel,-mood&page_size=1",
            "feel, mood DESC, id DESC",
        ),
        // Typed keys: the model's, and a nullable one to another table.
        ("ordering=-id", "id DESC"),
        ("ordering=place_id,mood", "place_id, mood, id"),
        ("ordering=-place_id", "place_id DESC, id DESC"),
    ] {
        let (forward, backward) = walk_on(&client, "parcels", query).await;
        let expected = parcels_ordered(&db, sql).await;
        assert_eq!(forward, expected, "?{query}: forward");
        assert_eq!(backward, expected, "?{query}: backward");
    }

    // The kinds a cursor carries: `t` for choices, `e` for an enum.
    let first = get(&client, "/parcels?ordering=mood,wrap").await;
    let next = first["nav"]["next"].as_str().unwrap();
    let decoded: Value = serde_json::from_slice(
        &base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(next)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(decoded["k"], "eti");

    // An enum's label that is not one of its, a label for a date: 400s.
    let encode =
        |json: Value| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(json.to_string());
    for (ordering, cursor) in [
        (
            "mood",
            encode(json!({ "o": "mood", "k": "ei", "v": ["angry", 3], "d": "n" })),
        ),
        (
            "feel",
            encode(json!({ "o": "feel", "k": "ei", "v": ["", 3], "d": "p" })),
        ),
    ] {
        let answer = client
            .get(&format!("/parcels?ordering={ordering}&cursor={cursor}"))
            .send()
            .await;
        assert_eq!(answer.status(), 400, "{cursor}: {}", answer.text());
    }
    // One written by hand that reads: after `ok` comes `happy`.
    let forged = encode(json!({ "o": "mood", "k": "ei", "v": ["ok", 1000], "d": "n" }));
    let page = get(
        &client,
        &format!("/parcels?ordering=mood&cursor={forged}&page_size=50"),
    )
    .await;
    let happy: Vec<(i64,)> = db
        .query_sql(
            "SELECT id FROM paging_parcel WHERE mood = 'happy' ORDER BY id",
            &[],
        )
        .await
        .unwrap();
    assert_eq!(
        ids(&page),
        happy.into_iter().map(|(id,)| id).collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn the_test_client_follows_a_cursor() {
    let Some((app, db)) = database("paging_client").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let mut page = client.list::<EventCursor>().param("ordering", "day").await;
    let mut seen = page
        .results
        .iter()
        .map(|e| e.id.unwrap())
        .collect::<Vec<_>>();
    while let Some(next) = page.next() {
        page = next.await;
        seen.extend(page.results.iter().map(|e| e.id.unwrap()));
    }
    assert_eq!(seen, ordered(&db, "e.day").await);
    let back = page.prev().expect("a previous page").await;
    assert_eq!(back.len(), 4);
}
