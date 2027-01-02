//! A browser signed in with cookies (`Auth::cookies`): a sign-in sets
//! `zeste_access` and `zeste_refresh` (`HttpOnly`, `SameSite`), a request
//! with the access cookie is the user's, a refresh and a sign-out by the
//! refresh cookie; a request the cookie authenticates that may change
//! something must come from the site (its `Origin`), one with an
//! `Authorization` header is not checked.

use super::jar::Jar;
use super::*;
use zeste_auth::Cookies;

fn cookied() -> zeste::Application {
    with(
        Auth::new("test-secret").rotate_refresh().cookies(
            Cookies::new()
                .insecure()
                .trusted_origin("https://app.railway.example"),
        ),
    )
}

/// A cookie's value in `Set-Cookie` headers.
fn set(answer: &zeste::testing::Response, name: &str) -> Option<String> {
    answer
        .headers()
        .iter()
        .filter(|(n, _)| n == "set-cookie")
        .find_map(|(_, v)| v.strip_prefix(&format!("{name}=")).map(str::to_owned))
}

#[zeste::test(app = cookied(), seed = "../../seed.sql")]
async fn a_browser_signed_in_with_cookies(t: Test) {
    ana(&t).await;
    let client = t.client();
    let signed = client
        .post("/auth/token")
        .json(&json!({ "username": "ana", "password": "ana-password" }))
        .await;
    signed.assert_status(200);
    let access = set(&signed, "zeste_access").unwrap();
    assert!(
        access.contains("; Path=/; Max-Age=300; HttpOnly; SameSite=Lax"),
        "{access}"
    );
    assert!(!access.contains("Secure"), "{access}");
    let refresh = set(&signed, "zeste_refresh").unwrap();
    assert!(
        refresh.contains("; Path=/; Max-Age=1296000; HttpOnly"),
        "{refresh}"
    );
    let access = access.split(';').next().unwrap().to_owned();
    let refresh = refresh.split(';').next().unwrap().to_owned();

    // The access cookie is the user: a resource, and zeste-auth's own.
    let me = client
        .get("/auth/me")
        .header("cookie", &format!("zeste_access={access}"))
        .await;
    assert_eq!(me.assert_status(200).json()["username"], "ana");
    let reservations = client
        .get("/reservations")
        .header("cookie", &format!("theme=dark; zeste_access={access}"))
        .await;
    reservations.assert_status(200);

    // A POST with the cookie: from the site, or a 403.
    let elsewhere = client
        .post("/reservations")
        .header("cookie", &format!("zeste_access={access}"))
        .header("host", "railway.example")
        .header("origin", "https://evil.example")
        .json(&json!({}))
        .unchecked()
        .await;
    assert_eq!(elsewhere.status(), 403);
    assert!(
        elsewhere.json()["detail"]
            .as_str()
            .unwrap()
            .starts_with("CSRF:")
    );
    let site = client
        .post("/reservations")
        .header("cookie", &format!("zeste_access={access}"))
        .header("host", "railway.example")
        .header("origin", "https://railway.example")
        .json(&json!({}))
        .unchecked()
        .await;
    assert_ne!(site.status(), 403, "{}", site.text());
    let trusted = client
        .post("/reservations")
        .header("cookie", &format!("zeste_access={access}"))
        .header("host", "api.railway.example")
        .header("origin", "https://app.railway.example")
        .json(&json!({}))
        .unchecked()
        .await;
    assert_ne!(trusted.status(), 403, "{}", trusted.text());

    // A refresh by the cookie: new cookies (rotated).
    let refreshed = client
        .post("/auth/token/refresh")
        .header("cookie", &format!("zeste_refresh={refresh}"))
        .json(&json!({}))
        .await;
    refreshed.assert_status(200);
    assert!(set(&refreshed, "zeste_access").is_some());
    let rotated = set(&refreshed, "zeste_refresh").unwrap();
    let rotated = rotated.split(';').next().unwrap().to_owned();
    assert_ne!(rotated, refresh);

    // Signing out by the cookie clears both.
    let out = client
        .post("/auth/logout")
        .header("cookie", &format!("zeste_refresh={rotated}"))
        .json(&json!({}))
        .await;
    out.assert_status(200);
    assert!(
        set(&out, "zeste_access")
            .unwrap()
            .starts_with("; Path=/; Max-Age=0")
    );
    assert!(
        set(&out, "zeste_refresh")
            .unwrap()
            .starts_with("; Path=/; Max-Age=0")
    );
}

/// A page's form posted to `/auth/token`: a `303` to `next`, the cookies
/// set; refused, back to the page the form was on, `failed=1` added.
#[zeste::test(app = cookied(), seed = "../../seed.sql")]
async fn a_page_s_form_signs_in(t: Test) {
    ana(&t).await;
    let client = t.client();
    let form = |body: &'static str| {
        client
            .post("/auth/token")
            .body("application/x-www-form-urlencoded", body)
            .header("host", "railway.example")
            .header(
                "referer",
                "https://railway.example/connexion?next=%2Fmes-prets",
            )
            .unchecked()
    };
    let signed = form("username=ana&password=ana-password&next=%2Fmes-prets").await;
    assert_eq!(signed.status(), 303);
    assert_eq!(signed.header("location"), Some("/mes-prets"));
    assert!(set(&signed, "zeste_access").is_some());
    let refused = form("username=ana&password=wrong&next=%2Fmes-prets").await;
    assert_eq!(refused.status(), 303);
    assert_eq!(
        refused.header("location"),
        Some("/connexion?next=%2Fmes-prets&failed=1")
    );
    assert!(set(&refused, "zeste_access").is_none());
    // `next` elsewhere than the site: the root.
    let away = form("username=ana&password=ana-password&next=https%3A%2F%2Fevil.example").await;
    assert_eq!(away.header("location"), Some("/"));
}

/// A form refused says why in the page's query, one reason at a time.
#[zeste::test(app = cookied(), seed = "../../seed.sql")]
async fn a_form_refused_says_why(t: Test) {
    ana(&t).await;
    let client = t.client();
    let form = |body: &'static str, back: String| {
        client
            .post("/auth/token")
            .body("application/x-www-form-urlencoded", body)
            .header("host", "railway.example")
            .header("referer", &format!("https://railway.example{back}"))
            .unchecked()
    };
    let mut back = "/connexion?next=%2Fa".to_owned();
    let refused = form("username=ana", back.clone()).await;
    assert_eq!(
        refused.header("location"),
        Some("/connexion?next=%2Fa&failed=invalid&fields=password")
    );
    // Five wrong passwords, each from the page the one before went to.
    for _ in 0..5 {
        let refused = form("username=ana&password=wrong", back).await;
        back = refused.header("location").unwrap().to_owned();
        assert_eq!(back, "/connexion?next=%2Fa&failed=1");
    }
    let limited = form("username=ana&password=ana-password", back).await;
    let back = limited.header("location").unwrap();
    let wait = back
        .strip_prefix("/connexion?next=%2Fa&failed=throttled&wait=")
        .unwrap_or_else(|| panic!("{back}"));
    assert!((1..=120).contains(&wait.parse::<u32>().unwrap()), "{wait}");
}

/// A form posted by another site's page would sign its reader in to an
/// account that is not theirs: refused, nothing set.
#[zeste::test(app = cookied(), seed = "../../seed.sql")]
async fn a_form_from_another_site_is_refused(t: Test) {
    ana(&t).await;
    let client = t.client();
    let form = |headers: &[(&'static str, &'static str)]| {
        let mut request = client.post("/auth/token").body(
            "application/x-www-form-urlencoded",
            "username=ana&password=ana-password",
        );
        for (name, value) in headers {
            request = request.header(name, value);
        }
        request.header("host", "railway.example").unchecked()
    };
    for elsewhere in [
        ("origin", "https://evil.example"),
        ("origin", "null"),
        ("referer", "https://evil.example/page"),
    ] {
        let refused = form(&[elsewhere]).await;
        assert_eq!(refused.status(), 403, "{elsewhere:?}");
        assert!(set(&refused, "zeste_access").is_none());
    }
    // The site, an origin it trusts, a browser that says nothing.
    for from in [
        &[("origin", "https://railway.example")][..],
        &[("origin", "https://app.railway.example")],
        &[],
    ] {
        assert_eq!(form(from).await.status(), 303, "{from:?}");
    }
}

/// A `POST` as a browser on the site sends it: the jar's cookies for
/// `path`, its `Origin`; what the answer sets kept.
async fn posted(client: &Client, jar: &Jar, path: &str, body: Value) -> zeste::testing::Response {
    let answer = client
        .post(path)
        .header("cookie", &jar.header(path))
        .header("host", "railway.example")
        .header("origin", "https://railway.example")
        .json(&body)
        .unchecked()
        .await;
    jar.store(&answer);
    answer
}

/// A browser signs out with the cookies it holds: `logout` reads the
/// refresh cookie (its path covers the sign-outs) and clears both.
#[zeste::test(app = cookied(), seed = "../../seed.sql")]
async fn a_browser_signs_out_with_its_own_cookies(t: Test) {
    ana(&t).await;
    let (client, jar) = (t.client(), Jar::default());
    let signed = posted(&client, &jar, "/auth/token", sign_in()).await;
    signed.assert_status(200);
    assert_eq!(jar.named("zeste_refresh")[0].path, "/");
    assert!(jar.header("/auth/logout").contains("zeste_refresh="));
    posted(&client, &jar, "/auth/token/refresh", json!({}))
        .await
        .assert_status(200);
    let out = posted(&client, &jar, "/auth/logout", json!({})).await;
    out.assert_status(200);
    assert!(jar.named("zeste_access").is_empty(), "{jar:?}");
    assert!(jar.named("zeste_refresh").is_empty(), "{jar:?}");
}

/// Cookies an older zeste set (the refresh one below `/auth`): a
/// sign-out expires them, `logout` even without the refresh token the
/// browser no longer sends it, `logout/all` by the access cookie.
#[zeste::test(app = cookied(), seed = "../../seed.sql")]
async fn a_sign_out_expires_the_old_refresh_cookie(t: Test) {
    ana(&t).await;
    for route in ["/auth/logout", "/auth/logout/all"] {
        let (client, jar) = (t.client(), Jar::default());
        let pair = client.post("/auth/token").json(&sign_in()).await;
        let pair = pair.assert_status(200).json();
        jar.put("zeste_access", pair["access"].as_str().unwrap(), "/");
        jar.put(
            "zeste_refresh",
            pair["refresh"].as_str().unwrap(),
            "/auth/token",
        );
        assert!(!jar.header(route).contains("zeste_refresh="));
        let out = posted(&client, &jar, route, json!({})).await;
        assert!(jar.named("zeste_access").is_empty(), "{route}: {jar:?}");
        assert!(jar.named("zeste_refresh").is_empty(), "{route}: {jar:?}");
        if route.ends_with("/all") {
            out.assert_status(200);
        }
    }
}

/// A sign-in sets the refresh cookie at its new path and expires one an
/// older zeste left at `/auth/token` (it would be sent first there).
#[zeste::test(app = cookied(), seed = "../../seed.sql")]
async fn a_sign_in_replaces_the_old_refresh_cookie(t: Test) {
    ana(&t).await;
    let (client, jar) = (t.client(), Jar::default());
    jar.put("zeste_refresh", "stale", "/auth/token");
    jar.put("zeste_refresh", "stale", "/auth");
    posted(&client, &jar, "/auth/token", sign_in())
        .await
        .assert_status(200);
    let refresh = jar.named("zeste_refresh");
    assert_eq!(refresh.len(), 1, "{jar:?}");
    assert_eq!(refresh[0].path, "/");
}

fn sign_in() -> Value {
    json!({ "username": "ana", "password": "ana-password" })
}
