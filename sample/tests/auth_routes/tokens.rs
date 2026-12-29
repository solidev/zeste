//! Refresh tokens rotated or not, signing out (one token, everywhere).

use super::*;

#[zeste::test(app = railway(), seed = "../../seed.sql")]
async fn rotating_refresh_tokens(t: Test) {
    ana(&t).await;
    let (_, pair) = post(
        &t.client(),
        "/auth/token",
        json!({ "username": "ana", "password": "ana-password" }),
    )
    .await;
    let (status, rotated) = post(
        &t.client(),
        "/auth/token/refresh",
        json!({ "refresh": pair["refresh"] }),
    )
    .await;
    assert_eq!(status, 200, "{rotated}");
    assert!(rotated["access"].is_string() && rotated["refresh"].is_string());
    assert_ne!(rotated["refresh"], pair["refresh"]);
    // The old one is refused from now on; the new one works, once.
    let (status, body) = post(
        &t.client(),
        "/auth/token/refresh",
        json!({ "refresh": pair["refresh"] }),
    )
    .await;
    assert_eq!(
        (status, &body["detail"]),
        (401, &json!("Token is blacklisted"))
    );
    let (status, again) = post(
        &t.client(),
        "/auth/token/refresh",
        json!({ "refresh": rotated["refresh"] }),
    )
    .await;
    assert_eq!(status, 200, "{again}");
    // simplejwt's claims carried over.
    let claims = zeste_auth::tokens::Jwt::new(b"test-secret", None, None)
        .check(again["refresh"].as_str().unwrap(), "refresh")
        .unwrap();
    assert_eq!(claims.token_type, "refresh");
}

#[zeste::test(app = plain(), seed = "../../seed.sql")]
async fn without_rotation_a_refresh_gives_an_access_token(t: Test) {
    ana(&t).await;
    let (_, pair) = post(
        &t.client(),
        "/auth/token",
        json!({ "username": "ana", "password": "ana-password" }),
    )
    .await;
    for _ in 0..2 {
        let (status, body) = post(
            &t.client(),
            "/auth/token/refresh",
            json!({ "refresh": pair["refresh"] }),
        )
        .await;
        assert_eq!(status, 200);
        assert!(body.get("refresh").is_none(), "{body}");
    }
}

#[zeste::test(app = railway(), seed = "../../seed.sql")]
async fn signing_out(t: Test) {
    ana(&t).await;
    let client = t.client().sign_in("ana", "ana-password").await;
    let answer = client.logout().await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    assert_eq!(
        answer.json(),
        json!({ "detail": "Successfully logged out." })
    );
    // Twice: the token is refused.
    let answer = client.logout().await;
    assert_eq!(
        (answer.status(), answer.json()["detail"].clone()),
        (401, json!("Token is blacklisted"))
    );
    // The access token lives until it expires, as simplejwt's.
    assert_eq!(client.get("/auth/me").await.status(), 200);
    // A body without a refresh token, or with a wrong one.
    let (status, body) = post(&t.client(), "/auth/logout", json!({})).await;
    assert_eq!(
        (status, body),
        (400, json!({ "refresh": ["This field is required."] }))
    );
    let (status, body) = post(&t.client(), "/auth/logout", json!({ "refresh": "x.y.z" })).await;
    assert_eq!(
        (status, body),
        (
            401,
            json!({ "detail": "Token is invalid or expired", "code": "token_not_valid" })
        )
    );
}

#[zeste::test(app = railway(), seed = "../../seed.sql")]
async fn signing_out_everywhere(t: Test) {
    ana(&t).await;
    let phone = t.client().sign_in("ana", "ana-password").await;
    let laptop = t.client().sign_in("ana", "ana-password").await;
    // Anonymous: 401.
    let answer = t.client().post("/auth/logout/all").await;
    assert_eq!(answer.status(), 401);
    let answer = laptop.post("/auth/logout/all").await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    assert_eq!(
        answer.json(),
        json!({ "detail": "Successfully logged out everywhere." })
    );
    // Every refresh token issued before: the phone's, the laptop's.
    for client in [&phone, &laptop] {
        assert_eq!(client.logout().await.status(), 401);
    }
    // A sign-in after it is not refused (a second later: a token says its
    // time in seconds).
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let again = t.client().sign_in("ana", "ana-password").await;
    assert_eq!(again.logout().await.status(), 200);
    // `auth-clean` keeps what has not expired.
    t.command("auth-clean", Vec::<String>::new()).await.unwrap();
    let rows: Vec<(i64,)> =
        t.db.query_sql("SELECT count(*) FROM zeste_auth_blacklist", &[])
            .await
            .unwrap();
    assert!(rows[0].0 >= 2, "{rows:?}");
    t.db.execute_sql(
        "UPDATE zeste_auth_blacklist SET expires = now() - interval '1 second'",
        &[],
    )
    .await
    .unwrap();
    t.command("auth-clean", Vec::<String>::new()).await.unwrap();
    let rows: Vec<(i64,)> =
        t.db.query_sql("SELECT count(*) FROM zeste_auth_blacklist", &[])
            .await
            .unwrap();
    assert_eq!(rows[0].0, 0);
}
