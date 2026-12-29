//! Tokens: signed in, refreshed, blacklisted, under a trailing slash.

use super::*;

// A password hashed again at a sign-in: not in a transaction rolled
// back, where a test user's few iterations are kept.
#[zeste::test(schema, seed = "../../seed.sql")]
async fn tokens(t: Test) {
    let db = t.db.clone();
    // Every group there is: what `dbcheck` compares the rules' slugs with.
    {
        use zeste_auth::AuthGroups as _;
        let all = accounts_models::auth_groups().all(&db).await.unwrap();
        assert_eq!(all, Some(vec!["drivers".to_owned(), "shippers".to_owned()]));
    }
    passwords(&db).await;
    let memory = Memory::new();
    let app = app(&memory, auth());
    let state = app.state(db.clone());

    let (status, body) = call(
        &app,
        &state,
        "POST",
        "/auth/token",
        None,
        json!({ "username": "alice" }),
        None,
    )
    .await;
    assert_eq!(
        (status, &body["password"][0]),
        (400, &json!("This field is required."))
    );
    let (status, body) = call(
        &app,
        &state,
        "POST",
        "/auth/token",
        None,
        json!({ "username": "alice", "password": "nope" }),
        None,
    )
    .await;
    assert_eq!(status, 401, "{body}");
    assert_eq!(
        body["detail"],
        "No active account found with the given credentials"
    );
    // By name or by address, whatever the case.
    let (status, pair) = call(
        &app,
        &state,
        "POST",
        "/auth/token",
        None,
        json!({ "username": "ALICE@railway.example", "password": "alice-password" }),
        None,
    )
    .await;
    assert_eq!(status, 200, "{pair}");
    let access = pair["access"].as_str().unwrap().to_owned();

    // The access token signs in, as alice: her reservations only.
    let (status, mine) = call(
        &app,
        &state,
        "GET",
        "/reservations",
        Some(&access),
        Value::Null,
        None,
    )
    .await;
    assert_eq!(status, 200, "{mine}");
    let (_, by_token) = call(
        &app,
        &state,
        "GET",
        "/reservations",
        Some("alice-token"),
        Value::Null,
        None,
    )
    .await;
    assert_eq!(
        mine["results"], by_token["results"],
        "the railway's own tokens still sign in"
    );
    assert!(!mine["results"].as_array().unwrap().is_empty());
    // A JWT that is not ours: refused, not anonymous.
    let forged = zeste_auth::tokens::Jwt::new(b"another", None, None).make(
        "access",
        3,
        300,
        Default::default(),
    );
    let (status, _) = call(
        &app,
        &state,
        "GET",
        "/reservations",
        Some(&forged),
        Value::Null,
        None,
    )
    .await;
    assert_eq!(status, 401);

    // Refreshed; a refresh token is not an access token, and the other way round.
    let (status, refreshed) = call(
        &app,
        &state,
        "POST",
        "/auth/token/refresh",
        None,
        json!({ "refresh": pair["refresh"] }),
        None,
    )
    .await;
    assert_eq!(status, 200, "{refreshed}");
    let (status, _) = call(
        &app,
        &state,
        "GET",
        "/reservations",
        Some(refreshed["access"].as_str().unwrap()),
        Value::Null,
        None,
    )
    .await;
    assert_eq!(status, 200);
    let (status, _) = call(
        &app,
        &state,
        "POST",
        "/auth/token/refresh",
        None,
        json!({ "refresh": access }),
        None,
    )
    .await;
    assert_eq!(status, 401);
    let (status, _) = call(
        &app,
        &state,
        "GET",
        "/reservations",
        Some(pair["refresh"].as_str().unwrap()),
        Value::Null,
        None,
    )
    .await;
    assert_eq!(status, 401);
    // A bearer that is not a JWT, and not one of the application's own
    // tokens: wrong credentials, even where anyone may read.
    for (bearer, expected) in [
        (Some("garbage"), 401),
        (Some("root-token"), 200),
        (None, 200),
    ] {
        let (status, body) =
            call(&app, &state, "GET", "/stations", bearer, Value::Null, None).await;
        assert_eq!(status, expected, "{bearer:?}: {body}");
    }
    // `.auth(..)` after the plugin: still wrapped by it, the JWTs checked.
    let reordered = self::app(&memory, auth()).auth(accounts_ops::TokenAuth);
    let reordered_state = reordered.state(db.clone());
    for bearer in [pair["access"].as_str().unwrap(), "root-token"] {
        let (status, body) = call(
            &reordered,
            &reordered_state,
            "GET",
            "/reservations",
            Some(bearer),
            Value::Null,
            None,
        )
        .await;
        assert_eq!(status, 200, "{body}");
    }

    // Signed in: last_login is set. simplejwt's claims.
    let rows: Vec<(Option<String>,)> = db
        .query_sql(
            "SELECT CAST(last_login AS text) FROM accounts_user WHERE id = 3",
            &[],
        )
        .await
        .unwrap();
    assert!(rows[0].0.is_some());
    let claims = zeste_auth::tokens::Jwt::new(b"test-secret", None, None)
        .check(&access, "access")
        .unwrap();
    assert_eq!(claims.user_id, "3");

    // An inactive account does not sign in.
    db.execute_sql(
        "UPDATE accounts_user SET is_active = false WHERE id = 4",
        &[],
    )
    .await
    .unwrap();
    let (status, _) = call(
        &app,
        &state,
        "POST",
        "/auth/token",
        None,
        json!({ "username": "bob", "password": "bob-password" }),
        None,
    )
    .await;
    assert_eq!(status, 401);

    // A hash with fewer iterations than today's is made again.
    db.execute_sql(
        "UPDATE accounts_user SET password = $1 WHERE id = 1",
        &[zeste::query::Value::Text(
            zeste_auth::password::Hasher::hash(
                &zeste_auth::password::Pbkdf2 { iterations: 500 },
                "root-password",
            )
            .unwrap(),
        )],
    )
    .await
    .unwrap();
    let (status, _) = call(
        &app,
        &state,
        "POST",
        "/auth/token",
        None,
        json!({ "username": "root", "password": "root-password" }),
        None,
    )
    .await;
    assert_eq!(status, 200);
    let rows: Vec<(String,)> = db
        .query_sql("SELECT password FROM accounts_user WHERE id = 1", &[])
        .await
        .unwrap();
    assert!(
        rows[0].0.starts_with("pbkdf2_sha256$1000$"),
        "{}",
        rows[0].0
    );
    assert!(memory.outbox().is_empty());
}

// The routes follow the application's trailing slash: `/auth/token/` under
// `Always`, and `/auth/token` is then a 404.
#[zeste::test(schema, seed = "../../seed.sql")]
async fn tokens_under_a_trailing_slash(t: Test) {
    let db = t.db.clone();
    passwords(&db).await;
    let app = app(&Memory::new(), auth()).trailing_slash(zeste::api::TrailingSlash::Always);
    let state = app.state(db.clone());
    let alice = json!({ "username": "alice", "password": "alice-password" });
    let (status, pair) = call(
        &app,
        &state,
        "POST",
        "/auth/token/",
        None,
        alice.clone(),
        None,
    )
    .await;
    assert_eq!(status, 200, "{pair}");
    let client = zeste::testing::Client::with_state(&app, state.clone());
    let refused = client.post("/auth/token").json(&alice).unchecked().await;
    assert_eq!(refused.status(), 404);
    let (status, _) = call(
        &app,
        &state,
        "POST",
        "/auth/token/refresh/",
        None,
        json!({ "refresh": pair["refresh"] }),
        None,
    )
    .await;
    assert_eq!(status, 200);
    // The access token signs in on the API, in the same form.
    let (status, mine) = call(
        &app,
        &state,
        "GET",
        "/reservations/",
        pair["access"].as_str(),
        Value::Null,
        None,
    )
    .await;
    assert_eq!(status, 200, "{mine}");
    // The document says the same paths.
    let paths = &app.openapi()["paths"];
    for path in [
        "/auth/token/",
        "/auth/token/refresh/",
        "/auth/code/",
        "/reservations/",
    ] {
        assert!(paths.get(path).is_some(), "{path}");
    }
    assert!(paths.get("/auth/token").is_none());
}
