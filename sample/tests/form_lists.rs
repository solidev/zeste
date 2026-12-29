//! A list sent in a form: a line's images, a many-to-many
//! (`#[input(m2m = LINE_IMAGES)]`), written from a form's texts. A JSON
//! list in one text (`[1, 2]`), a comma list, one key: all read as keys,
//! and a key that names no image is a 400 on the field, never the
//! database's error.

use serde_json::{Value, json};
use zeste::prelude::*;
use zeste::testing::{Client, Multipart, Test};

const STAFF: &str = "staff-token";

/// Three images, their ids.
async fn images(db: &Db) -> [i64; 3] {
    let rows: Vec<(i64,)> = db
        .query_sql(
            "INSERT INTO network_image (file) VALUES ('a.png'), ('b.png'), ('c.png') RETURNING id",
            &[],
        )
        .await
        .unwrap();
    [rows[0].0, rows[1].0, rows[2].0]
}

/// The ids of a line's images, in order.
fn sorted(images: &Value) -> Vec<i64> {
    let mut ids: Vec<i64> = images
        .as_array()
        .map(|ids| ids.iter().filter_map(Value::as_i64).collect())
        .unwrap_or_default();
    ids.sort();
    ids
}

/// A line created by a form, `images` sent as given: the status and body.
async fn created(c: &Client, code: &str, images: &[&str]) -> (u16, Value) {
    let mut form = Multipart::new().text("code", code).text("name", "Ligne");
    for value in images {
        form = form.text("images", value);
    }
    let answer = c.post("/lines").token(STAFF).multipart(form).await;
    let body = serde_json::from_slice(answer.bytes()).unwrap_or(Value::Null);
    (answer.status(), body)
}

#[zeste::test(seed = "../seed.sql")]
async fn a_many_to_many_sent_in_a_form_as_one_text(t: Test) {
    let [a, b, _] = images(&t.db).await;
    let both = sorted(&json!([a, b]));
    let c = t.client();
    let (status, body) = created(&c, "F1", &[&format!("[{a}, {b}]")]).await;
    assert_eq!(
        (status, sorted(&body["images"])),
        (201, both.clone()),
        "{body}"
    );
    let (status, body) = created(&c, "F2", &[&format!("{b},{a}")]).await;
    assert_eq!(
        (status, sorted(&body["images"])),
        (201, both.clone()),
        "{body}"
    );
    let (status, body) = created(&c, "F3", &[&a.to_string()]).await;
    assert_eq!((status, sorted(&body["images"])), (201, vec![a]), "{body}");
}

#[zeste::test(seed = "../seed.sql")]
async fn a_missing_key_sent_in_a_form_is_the_fields_error(t: Test) {
    let [a, _, _] = images(&t.db).await;
    let c = t.client();
    let (status, body) = created(&c, "F4", &[&format!("[{a}, 999999]")]).await;
    assert_eq!(status, 400, "{body}");
    assert_eq!(
        body["images"],
        json!(["Invalid pk \"999999\" - object does not exist."])
    );
    let (status, body) = created(&c, "F5", &["[x"]).await;
    assert_eq!(status, 400, "{body}");
    assert!(body["images"].is_array(), "{body}");
}

#[zeste::test(seed = "../seed.sql")]
async fn a_name_sent_twice_in_a_form_is_a_list(t: Test) {
    let [a, b, _] = images(&t.db).await;
    let both = sorted(&json!([a, b]));
    let c = t.client();
    let (status, body) = created(&c, "F6", &[&a.to_string(), &b.to_string()]).await;
    assert_eq!((status, sorted(&body["images"])), (201, both), "{body}");
}

#[zeste::test(seed = "../seed.sql")]
async fn a_urlencoded_body_is_a_form(t: Test) {
    let [a, b, _] = images(&t.db).await;
    let both = sorted(&json!([a, b]));
    let form = format!("code=F7&name=Ligne+7&images={a}&images={b}");
    let answer = t
        .client()
        .post("/lines")
        .token(STAFF)
        .body("application/x-www-form-urlencoded", form)
        .await;
    let body: Value = serde_json::from_slice(answer.bytes()).unwrap_or(Value::Null);
    assert_eq!(answer.status(), 201, "{body}");
    assert_eq!(
        (body["name"].as_str(), sorted(&body["images"])),
        (Some("Ligne 7"), both)
    );
}

#[zeste::test(seed = "../seed.sql")]
async fn a_multi_select_left_empty_empties_the_set(t: Test) {
    let [a, _, _] = images(&t.db).await;
    let c = t.client();
    let (status, body) = created(&c, "F8", &[&a.to_string()]).await;
    assert_eq!(status, 201, "{body}");
    // Nothing selected: the browser sends nothing, `unchecked` says it.
    let answer = c
        .patch(&format!("/lines/{}", body["id"]))
        .token(STAFF)
        .body("application/x-www-form-urlencoded", "unchecked=images")
        .await;
    let body: Value = serde_json::from_slice(answer.bytes()).unwrap_or(Value::Null);
    assert_eq!(
        (answer.status(), &body["images"]),
        (200, &json!([])),
        "{body}"
    );
}
