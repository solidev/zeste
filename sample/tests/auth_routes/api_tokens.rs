//! Personal API tokens (`Auth::api_tokens`): a signed-in user makes one
//! (shown once), lists them (never the token), calls the API with it
//! (`Bearer zeste_…`, `Token zeste_…`), revokes it; another user's token is
//! not theirs to revoke; an expired or revoked token is a 401; an
//! inactive user's tokens are refused.

use super::*;

fn tokened() -> zeste::Application {
    with(Auth::new("test-secret").api_tokens())
}

async fn sign_in(client: &Client, name: &str, password: &str) -> String {
    let (_, body) = post(
        client,
        "/auth/token",
        json!({ "username": name, "password": password }),
    )
    .await;
    body["access"].as_str().unwrap().to_owned()
}

#[zeste::test(app = tokened(), seed = "../../seed.sql")]
async fn a_personal_token_made_used_and_revoked(t: Test) {
    ana(&t).await;
    let client = t.client();
    let access = sign_in(&client, "ana", "ana-password").await;
    let bearer = |token: &str| format!("Bearer {token}");
    // Made: shown once.
    let made = client
        .post("/auth/tokens")
        .header("authorization", &bearer(&access))
        .json(&json!({ "name": "the backup script", "days": 30 }))
        .await;
    made.assert_status(201);
    let made = made.json();
    let token = made["token"].as_str().unwrap().to_owned();
    assert!(token.starts_with("zeste_") && token.len() > 40, "{token}");
    assert_eq!(made["prefix"], token[..10]);
    assert!(made["expires"].is_string());
    // Listed: never the token.
    let listed = client
        .get("/auth/tokens")
        .header("authorization", &bearer(&access))
        .await
        .json();
    assert_eq!(listed.as_array().unwrap().len(), 1);
    assert_eq!(listed[0]["name"], "the backup script");
    assert!(listed[0].get("token").is_none());
    // Used, as a bearer token or as DRF's `Token`.
    let me = client
        .get("/auth/me")
        .header("authorization", &bearer(&token))
        .await;
    assert_eq!(me.json()["username"], "ana");
    let me = client
        .get("/auth/me")
        .header("authorization", &format!("Token {token}"))
        .await;
    assert_eq!(me.json()["username"], "ana");
    // A token that is not one: 401.
    let wrong = client
        .get("/auth/me")
        .header("authorization", "Bearer zeste_nothing")
        .unchecked()
        .await;
    assert_eq!(wrong.status(), 401);
    // Another user may not revoke it.
    t.user("bruno").password("bruno-password").await;
    let bob = sign_in(&client, "bruno", "bruno-password").await;
    let id = made["id"].as_i64().unwrap();
    let path = format!("/auth/tokens/{id}");
    let refused = client
        .delete(&path)
        .header("authorization", &bearer(&bob))
        .unchecked()
        .await;
    assert_eq!(refused.status(), 404);
    // Revoked by its user: refused from then on.
    let revoked = client
        .delete(&path)
        .header("authorization", &bearer(&access))
        .await;
    assert_eq!(revoked.status(), 204);
    let gone = client
        .get("/auth/me")
        .header("authorization", &bearer(&token))
        .unchecked()
        .await;
    assert_eq!(gone.status(), 401);
}

#[zeste::test(app = tokened(), seed = "../../seed.sql")]
async fn an_expired_or_inactive_token_is_refused(t: Test) {
    ana(&t).await;
    let client = t.client();
    let access = sign_in(&client, "ana", "ana-password").await;
    let make = async |body: Value| {
        client
            .post("/auth/tokens")
            .header("authorization", &format!("Bearer {access}"))
            .json(&body)
            .unchecked()
            .await
    };
    let wrong = make(json!({ "name": "", "days": 0 })).await;
    assert_eq!(wrong.status(), 400);
    assert!(wrong.json()["name"].is_array());
    let token = make(json!({ "name": "CI" })).await.json()["token"]
        .as_str()
        .unwrap()
        .to_owned();
    let me = || {
        client
            .get("/auth/me")
            .header("authorization", &format!("Bearer {token}"))
            .unchecked()
    };
    assert_eq!(me().await.status(), 200);
    t.db.execute_sql(
        "UPDATE zeste_auth_api_token SET expires = now() - interval '1 day'",
        &[],
    )
    .await
    .unwrap();
    assert_eq!(me().await.status(), 401);
    t.db.execute_sql("UPDATE zeste_auth_api_token SET expires = NULL", &[])
        .await
        .unwrap();
    t.db.execute_sql(
        "UPDATE accounts_user SET is_active = false WHERE username = 'ana'",
        &[],
    )
    .await
    .unwrap();
    assert_eq!(me().await.status(), 401);
}

/// The routes in the OpenAPI document, and a response that holds to it.
#[test]
fn the_document_describes_the_tokens() {
    let document = tokened().openapi();
    let paths = &document["paths"];
    assert!(paths["/auth/tokens"]["get"].is_object());
    assert!(paths["/auth/tokens"]["post"]["responses"]["201"].is_object());
    assert!(paths["/auth/tokens/{id}"]["delete"]["responses"]["204"].is_object());
}

// ANCHOR: scoped
/// A token limited to reading, another to some paths: a call outside its
/// scope is a 403, whatever the user may do; its last use is noted.
#[zeste::test(app = tokened(), seed = "../../seed.sql")]
async fn a_token_limited_to_reading_or_to_paths(t: Test) {
    ana(&t).await;
    let client = t.client();
    let access = sign_in(&client, "ana", "ana-password").await;
    let make = |scope: serde_json::Value| {
        let client = client.clone();
        let access = access.clone();
        async move {
            let mut sent = json!({ "name": "a script" });
            sent.as_object_mut()
                .unwrap()
                .extend(scope.as_object().unwrap().clone());
            let made = client
                .post("/auth/tokens")
                .header("authorization", &format!("Bearer {access}"))
                .json(&sent)
                .await;
            made.assert_status(201);
            made.json()["token"].as_str().unwrap().to_owned()
        }
    };
    // Read only: it reads, it does not write (not even another token).
    let reader = make(json!({ "read_only": true })).await;
    let as_reader = client.token(&reader);
    as_reader.get("/auth/me").await.assert_status(200);
    let another = as_reader
        .post("/auth/tokens")
        .json(&json!({ "name": "wider" }))
        .unchecked()
        .await;
    assert_eq!(another.status(), 403);
    // Some paths only: the stations, not the rest.
    let stations = make(json!({ "paths": ["/stations"] })).await;
    let as_stations = client.token(&stations);
    as_stations.get("/stations").await.assert_status(200);
    assert_eq!(as_stations.get("/auth/me").unchecked().await.status(), 403);
    // A path that does not start with `/` is refused when the token is made.
    let wrong = client
        .post("/auth/tokens")
        .header("authorization", &format!("Bearer {access}"))
        .json(&json!({ "name": "x", "paths": ["stations"] }))
        .unchecked()
        .await;
    assert_eq!(wrong.status(), 400);
    // Listed with its scope and its last use.
    let listed = client
        .get("/auth/tokens")
        .header("authorization", &format!("Bearer {access}"))
        .await
        .json();
    let reader_row = listed
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["read_only"] == true)
        .unwrap();
    assert!(reader_row["last_used"].is_string(), "{reader_row}");
    assert_eq!(listed[0]["paths"], json!(["/stations"]));
}
// ANCHOR_END: scoped
