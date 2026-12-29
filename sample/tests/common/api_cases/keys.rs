//! Limits answered in words, keys that are not integers.

use super::*;

/// The limits a request can reach: each is an
/// answer in words, none a 500.
pub async fn limits_are_answers_in_words(_db: &Db, c: &impl Client) {
    // A selection of fields nested too deep.
    let (status, body) = c.get("/stations?fields=a[b[c[d[e[f[g[h]]]]]]]").await;
    assert_eq!(status, 400, "{body}");
    assert!(body.to_string().contains("more than 5 levels"), "{body}");

    // A JSON body nested deeper than the parser follows.
    let mut deep = json!(1);
    for _ in 0..500 {
        deep = json!([deep]);
    }
    let (status, body) = c.send_as(STAFF, "POST", "/stations", deep).await;
    assert_eq!(status, 400, "{body}");
    assert!(body.to_string().contains("Invalid JSON"), "{body}");

    // A body larger than the limit (32 MiB): refused, not read.
    let large = json!({ "name": "x".repeat((32 << 20) + 1) });
    let (status, body) = c.send_as(STAFF, "POST", "/stations", large).await;
    assert_eq!(status, 413, "{body}");
    assert_eq!(body, json!({ "detail": "Request body too large." }));

    // A page larger than the largest: the largest, not an error.
    let (status, body) = c.get("/stations?page_size=99999999999").await;
    assert_eq!(status, 200, "{body}");
    assert!(
        body["nav"]["size"]
            .as_u64()
            .is_some_and(|size| size <= 50_000)
    );

    // An id that is not a key's number, or beyond any: not found.
    for id in ["99999999999999999999999999", "9999999999", "-1", "abc"] {
        let (status, body) = c.get(&format!("/stations/{id}")).await;
        assert_eq!(status, 404, "{id}: {body}");
    }
    // A number beyond its column in a filter: no row, or a 400, never a 500.
    let (status, body) = c.get("/stations?region=99999999999999").await;
    assert!(status == 200 || status == 400, "{status}: {body}");
}

pub async fn keys_that_are_not_integers(_db: &Db, c: &impl Client) {
    // A note's key is a UUID, made by zeste (a version 7) on insert, and
    // sent with the model's prefix: `note_…`.
    let (status, note) = c
        .request(
            "POST",
            "/notes",
            None,
            Some(json!({ "text": "Mind the gap", "station": 1 })),
        )
        .await;
    assert_eq!(status, 201, "{note}");
    let id = note["id"].as_str().unwrap_or_default().to_owned();
    let bare = id
        .strip_prefix("note_")
        .expect("sent with its prefix")
        .to_owned();
    let uuid = zeste::db::types::Uuid::parse_str(&bare).expect("a uuid");
    assert_eq!(uuid.get_version_num(), 7, "{id}");
    // A key to a model without a prefix is a number, as before.
    assert_eq!(note["station"], json!(1), "{note}");
    // Read, changed and deleted by it, in the URL.
    let (status, read) = c.get(&format!("/notes/{id}")).await;
    assert_eq!(
        (status, &read["text"]),
        (200, &json!("Mind the gap")),
        "{read}"
    );
    let (status, _) = c
        .request(
            "PATCH",
            &format!("/notes/{id}"),
            None,
            Some(json!({ "text": "Mind it" })),
        )
        .await;
    assert_eq!(status, 200);
    // Without its prefix, with another, or not a UUID: no note's key.
    assert_eq!(c.get(&format!("/notes/{bare}")).await.0, 404);
    assert_eq!(c.get(&format!("/notes/rep_{bare}")).await.0, 404);
    assert_eq!(c.get("/notes/note_12").await.0, 404);

    // A reply points to its note by the note's key, prefix and all; one
    // that does not exist, or a key of another model, is refused on its
    // field.
    let (status, reply) = c
        .request(
            "POST",
            "/replies",
            None,
            Some(json!({ "note": id, "text": "Noted" })),
        )
        .await;
    assert_eq!(status, 201, "{reply}");
    assert_eq!(reply["note"], json!(id));
    let reply_id = reply["id"].as_str().unwrap_or_default().to_owned();
    assert!(reply_id.starts_with("rep_"), "{reply}");
    for (sent, says) in [
        (
            json!("note_00000000-0000-7000-8000-000000000000"),
            "does not exist",
        ),
        (json!(format!("rep_{bare}")), "Expected a `note_…` key"),
        (json!(bare), "Expected a `note_…` key"),
    ] {
        let (status, refused) = c
            .request(
                "POST",
                "/replies",
                None,
                Some(json!({ "note": sent, "text": "Lost" })),
            )
            .await;
        assert_eq!(status, 400, "{refused}");
        assert!(refused["note"].to_string().contains(says), "{refused}");
    }
    // Nested both ways by the UUID, and an annotation through it.
    let (status, read) = c
        .get(&format!(
            "/replies/{reply_id}?fields=id,note_details,shouted"
        ))
        .await;
    assert_eq!(status, 200, "{read}");
    assert_eq!(read["note_details"]["id"], json!(id), "{read}");
    assert_eq!(read["shouted"], json!("MIND IT"), "{read}");
    let (status, read) = c.get(&format!("/notes/{id}?fields=id,replies")).await;
    assert_eq!(status, 200, "{read}");
    assert_eq!(read["replies"][0]["id"], json!(reply_id), "{read}");
    // Filtered by the note's key; without its prefix it is the filter's 400.
    let (status, found) = c.get(&format!("/replies?note={id}")).await;
    assert_eq!(
        (status, found["nav"]["count"].as_i64()),
        (200, Some(1)),
        "{found}"
    );
    for refused in [
        format!("/replies?note={bare}"),
        "/replies?note=note_12".to_owned(),
    ] {
        let (status, body) = c.get(&refused).await;
        assert_eq!(status, 400, "{refused}: {body}");
    }

    // An operator's key is the code it is given, with its prefix too.
    let (status, made) = c
        .request(
            "POST",
            "/operators",
            None,
            Some(json!({ "code": "oper_SNCF", "name": "SNCF Voyageurs" })),
        )
        .await;
    assert_eq!(
        (status, &made["code"]),
        (201, &json!("oper_SNCF")),
        "{made}"
    );
    let (status, read) = c.get("/operators/oper_SNCF").await;
    assert_eq!(
        (status, &read["name"]),
        (200, &json!("SNCF Voyageurs")),
        "{read}"
    );
    assert_eq!(c.get("/operators/SNCF").await.0, 404);
    assert_eq!(c.get("/operators/oper_sncf").await.0, 404);

    // The note goes, its reply with it (the database's cascade).
    let (status, _) = c
        .request("DELETE", &format!("/notes/{id}"), None, None)
        .await;
    assert_eq!(status, 204);
    assert_eq!(c.get(&format!("/notes/{id}")).await.0, 404);
}
