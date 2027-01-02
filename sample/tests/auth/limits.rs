//! The master password, by address, and the limits: the throttles' counters
//! of attempts.

use super::*;

#[zeste::test(seed = "../../seed.sql")]
async fn master_password_by_address_and_limits(t: Test) {
    let db = t.db.clone();
    passwords(&db).await;
    let memory = Memory::new();
    let master = zeste_auth::password::Hasher::hash(
        &zeste_auth::password::Pbkdf2 {
            iterations: ITERATIONS,
        },
        "open sesame",
    )
    .unwrap();
    let app = app(
        &memory,
        auth()
            .master_password(&master)
            .sign_in_by_ip("203.0.113.0/24", "carol")
            .unwrap()
            .allow_in_production(),
    );
    let state = app.state(db.clone());
    let jwt = zeste_auth::tokens::Jwt::new(b"test-secret", None, None);

    // The master password opens an account, and its token says so.
    let (status, pair) = call(
        &app,
        &state,
        "POST",
        "/auth/token",
        None,
        json!({ "username": "bob", "password": "open sesame" }),
        None,
    )
    .await;
    assert_eq!(status, 200, "{pair}");
    let claims = jwt
        .check(pair["access"].as_str().unwrap(), "access")
        .unwrap();
    assert_eq!(
        (claims.user_id.as_str(), &claims.extra["master"]),
        ("4", &json!(true))
    );
    // Not a superuser's.
    let (status, _) = call(
        &app,
        &state,
        "POST",
        "/auth/token",
        None,
        json!({ "username": "root", "password": "open sesame" }),
        None,
    )
    .await;
    assert_eq!(status, 401);

    // By address: the special name and password, from the network named.
    let by_ip = json!({ "username": "loginbyip", "password": "loginbyip" });
    let (status, pair) = call(
        &app,
        &state,
        "POST",
        "/auth/token",
        None,
        by_ip.clone(),
        Some("203.0.113.9"),
    )
    .await;
    assert_eq!(status, 200, "{pair}");
    let claims = jwt
        .check(pair["access"].as_str().unwrap(), "access")
        .unwrap();
    assert_eq!(
        (claims.user_id.as_str(), &claims.extra["by_ip"]),
        ("5", &json!(true))
    );
    let (status, _) = call(
        &app,
        &state,
        "POST",
        "/auth/token",
        None,
        by_ip,
        Some("198.51.100.1"),
    )
    .await;
    assert_eq!(status, 401);

    // Five attempts a minute per account, then a 429.
    for _ in 0..5 {
        let (status, _) = call(
            &app,
            &state,
            "POST",
            "/auth/token",
            None,
            json!({ "username": "alice", "password": "wrong" }),
            None,
        )
        .await;
        assert_eq!(status, 401);
    }
    let (status, _) = call(
        &app,
        &state,
        "POST",
        "/auth/token",
        None,
        json!({ "username": "alice", "password": "alice-password" }),
        None,
    )
    .await;
    assert_eq!(status, 429);
}

/// The attempts are counted in the throttle's counters: DRF's words and
/// `Retry-After` past them; the address behind the application's trusted
/// proxies; and, in the cache's Redis, one count for two processes.
#[zeste::test(seed = "../../seed.sql")]
async fn attempts_in_the_throttles_counters(t: Test) {
    let db = t.db.clone();
    passwords(&db).await;
    let memory = Memory::new();
    let wrong = || json!({ "username": "alice", "password": "wrong" });
    // Behind a trusted proxy, its client's address is counted: two
    // clients of one proxy, apart.
    let proxy: std::net::IpAddr = "10.0.0.1".parse().unwrap();
    let proxied = app(
        &memory,
        auth().attempts(2, std::time::Duration::from_secs(60)),
    )
    .trusted_proxies(vec![proxy]);
    let state = proxied.state(db.clone());
    let attempt = |name: &str, client: &str| {
        let client_of_proxy = zeste::testing::Client::with_state(&proxied, state.clone());
        client_of_proxy
            .post("/auth/token")
            .json(&json!({ "username": name, "password": "wrong" }))
            .peer("10.0.0.1:4000".parse().unwrap())
            .header("x-forwarded-for", client)
    };
    assert_eq!(attempt("alice", "198.51.100.1").await.status(), 401);
    assert_eq!(attempt("bob", "198.51.100.1").await.status(), 401);
    let refused = attempt("root", "198.51.100.1").await;
    assert_eq!(refused.status(), 429);
    let wait: u64 = refused.header("retry-after").unwrap().parse().unwrap();
    assert!((1..=120).contains(&wait), "{wait}");
    assert_eq!(
        refused.json(),
        json!({ "detail": format!("Request was throttled. Expected available in {wait} seconds.") })
    );
    assert_eq!(attempt("root", "198.51.100.2").await.status(), 401);

    // Two processes on one Redis: one count.
    let Some(url) = std::env::var("ZESTE_TEST_REDIS_URL")
        .ok()
        .filter(|url| !url.is_empty())
    else {
        return;
    };
    let prefix = format!(
        "zeste-test-attempts-{}-{}:",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let process = || {
        app(
            &memory,
            auth().attempts(3, std::time::Duration::from_secs(60)),
        )
        .with(zeste::cache::Cache::redis(&url).unwrap().prefix(&prefix))
    };
    let (one, two) = (process(), process());
    let (one_state, two_state) = (one.state(db.clone()), two.state(db.clone()));
    let mut statuses = Vec::new();
    for (app, state) in [
        (&one, &one_state),
        (&two, &two_state),
        (&one, &one_state),
        (&two, &two_state),
    ] {
        let (status, _) = call(app, state, "POST", "/auth/token", None, wrong(), None).await;
        statuses.push(status);
    }
    assert_eq!(statuses, [401, 401, 401, 429]);
}

/// Only the failures are counted: more right sign-ins than the limit from
/// one address; one of them does not clear the failures before it.
#[zeste::test(seed = "../../seed.sql")]
async fn a_right_sign_in_is_not_an_attempt(t: Test) {
    let db = t.db.clone();
    passwords(&db).await;
    let app = app(
        &Memory::new(),
        auth().attempts(3, std::time::Duration::from_secs(60)),
    );
    let state = app.state(db.clone());
    let sign_in = async |name: &str, password: &str| {
        let body = json!({ "username": name, "password": password });
        let peer = Some("198.51.100.1");
        let (status, _) = call(&app, &state, "POST", "/auth/token", None, body, peer).await;
        status
    };
    for _ in 0..6 {
        assert_eq!(sign_in("alice", "alice-password").await, 200);
    }
    for name in ["bob", "root", "nobody"] {
        assert_eq!(sign_in(name, "wrong").await, 401);
        if name != "nobody" {
            assert_eq!(sign_in("alice", "alice-password").await, 200);
        }
    }
    // The address had its three failures.
    assert_eq!(sign_in("alice", "alice-password").await, 429);
}
