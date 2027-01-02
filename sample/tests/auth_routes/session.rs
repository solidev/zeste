//! A browser kept signed in: its access cookie expired, a request is
//! renewed by the server from its refresh cookie, until something ends
//! the session (a sign-out, a new password, a blocked account); a page
//! asked with cookies that are refused is shown as to anyone.

use super::jar::Jar;
use super::*;
use zeste::api::Who;
use zeste::pages::{Html, Page, PageCall, PageError, Pages};
use zeste::testing::Response;
use zeste_auth::{Cookies, passwords};

async fn who(page: PageCall) -> Result<Html, PageError> {
    let user = page.ctx.user.as_ref().map(|user| user.id.to_string());
    Html::of(user.unwrap_or_else(|| "nobody".to_owned()))
}

async fn plain_page(_page: PageCall) -> Result<Html, PageError> {
    Html::of("for everyone")
}

fn pages() -> Pages {
    Pages::new()
        .page(Page::get("home").every_path("home").to(who))
        .page(Page::post("posted").every_path("home").to(who))
        .page(
            Page::get("mine")
                .every_path("mine")
                .allow(Who::Authenticated)
                .to(who),
        )
        .page(
            Page::get("kept")
                .every_path("kept")
                .cached(std::time::Duration::from_secs(60))
                .to(plain_page),
        )
        .page(Page::get("sign_in").every_path("sign-in").to(plain_page))
        .sign_in("sign_in")
}

fn with_cookies(cookies: Cookies) -> zeste::Application {
    with(
        Auth::new("test-secret")
            .rotate_refresh()
            .cookies(cookies.insecure()),
    )
    .with(pages())
    .with(zeste::cache::Cache::memory())
}

fn site() -> zeste::Application {
    with_cookies(Cookies::new())
}

/// What a browser with `jar` is answered at `path`, its cookies kept.
async fn read(client: &Client, jar: &Jar, path: &str) -> Response {
    let answer = client
        .get(path)
        .header("cookie", &jar.header(path))
        .unchecked()
        .await;
    jar.store(&answer);
    answer
}

/// A browser signed in as `ana`, her access cookie expired.
async fn expired(client: &Client) -> Jar {
    let jar = Jar::default();
    let signed = client
        .post("/auth/token")
        .json(&json!({ "username": "ana", "password": "ana-password" }))
        .await;
    jar.store(&signed);
    jar.expire("zeste_access");

    jar
}

#[zeste::test(app = site(), seed = "../../seed.sql")]
async fn an_expired_access_is_renewed(t: Test) {
    let ana = ana(&t).await.id.to_string();
    let client = t.client();
    let jar = expired(&client).await;
    let refresh = jar.named("zeste_refresh");
    let page = read(&client, &jar, "/mine").await;
    assert_eq!((page.status(), page.text()), (200, ana.clone()));
    // A new access cookie; the refresh token is the same one.
    assert_eq!(jar.named("zeste_access").len(), 1);
    assert_eq!(jar.named("zeste_refresh"), refresh);
    assert_eq!(page.header("cache-control"), Some("private, no-store"));
    // It then serves without being renewed.
    let again = read(&client, &jar, "/home").await;
    assert_eq!(again.text(), ana);
    assert_eq!(again.header("set-cookie"), None);
    // An access token that no longer reads (another secret), the API, a
    // route of the plugin: renewed as well.
    for path in ["/reservations", "/auth/me"] {
        jar.expire("zeste_access");
        jar.put("zeste_access", "eyJh.eyJi.c2ln", "/");
        read(&client, &jar, path).await.assert_status(200);
        assert_ne!(jar.named("zeste_access")[0].value, "eyJh.eyJi.c2ln");
    }
}

/// Two requests of one page at once: both renewed, neither refused by the
/// other.
#[zeste::test(app = site(), seed = "../../seed.sql")]
async fn requests_at_once_are_all_renewed(t: Test) {
    ana(&t).await;
    let client = t.client();
    let jar = expired(&client).await;
    let cookies = jar.header("/mine");
    let ask = || client.get("/mine").header("cookie", &cookies).unchecked();
    let (one, two) = tokio::join!(ask(), ask());
    assert_eq!((one.status(), two.status()), (200, 200));
}

/// A page kept for everyone: a renewed browser's answer is its own, and
/// the kept copy has no cookie.
#[zeste::test(app = site(), seed = "../../seed.sql")]
async fn a_kept_page_never_keeps_a_cookie(t: Test) {
    ana(&t).await;
    let client = t.client();
    let jar = expired(&client).await;
    let renewed = read(&client, &jar, "/kept").await;
    assert_eq!(renewed.header("cache-control"), Some("private, no-store"));
    assert!(renewed.header("set-cookie").is_some());
    let anyone = client.get("/kept").await;
    assert_eq!(anyone.header("set-cookie"), None);
    assert!(
        anyone
            .header("cache-control")
            .unwrap()
            .starts_with("public")
    );
}

/// What ends a session ends it everywhere, at the first request whose
/// access has expired: the cookies cleared, a page of one's own sends to
/// the sign-in page.
#[zeste::test(app = site(), seed = "../../seed.sql")]
async fn a_session_ended_elsewhere(t: Test) {
    let id = ana(&t).await.id.as_i64().unwrap();
    let client = t.client();
    let blocked = "UPDATE accounts_user SET is_active = false WHERE username = 'ana'";
    for end in ["signed out", "a new password", "blocked"] {
        let jar = expired(&client).await;
        let passwords = passwords::<User>(&t.app).unwrap();
        match end {
            "signed out" => {
                passwords.sign_out(&t.db, id).await.unwrap();
            }
            "a new password" => passwords.set(&t.db, id, "ana-password").await.unwrap(),
            _ => {
                t.db.execute_sql(blocked, &[]).await.unwrap();
            }
        }
        let page = read(&client, &jar, "/mine").await;
        assert_eq!(page.status(), 302, "{end}");
        assert_eq!(page.header("location"), Some("/sign-in?next=%2Fmine"));
        assert!(jar.named("zeste_refresh").is_empty(), "{end}: {jar:?}");
        assert_eq!(read(&client, &jar, "/home").await.text(), "nobody");
    }
}

/// An account blocked while its access token lives: the public pages are
/// still shown, the browser signed out.
#[zeste::test(app = site(), seed = "../../seed.sql")]
async fn refused_cookies_do_not_close_the_site(t: Test) {
    ana(&t).await;
    let client = t.client();
    let jar = Jar::default();
    let signed = client
        .post("/auth/token")
        .json(&json!({ "username": "ana", "password": "ana-password" }))
        .await;
    jar.store(&signed);
    let cookies = jar.header("/");
    let blocked = "UPDATE accounts_user SET is_active = false WHERE username = 'ana'";
    t.db.execute_sql(blocked, &[]).await.unwrap();
    let page = read(&client, &jar, "/home").await;
    assert_eq!((page.status(), page.text()), (200, "nobody".to_owned()));
    assert!(jar.header("/").is_empty(), "{jar:?}");
    // The API still says so.
    let api = client
        .get("/reservations")
        .header("cookie", &cookies)
        .unchecked();
    assert_eq!(api.await.status(), 401);
    // A header is the client's own: its refusal is said.
    let token = signed.json()["access"].as_str().unwrap().to_owned();
    let header = client.token(&token).get("/home").unchecked().await;
    assert_eq!(header.status(), 401);
}

/// A form posted once the access has expired: renewed, nothing lost; from
/// another site: refused, as any request a cookie signs in.
#[zeste::test(app = site(), seed = "../../seed.sql")]
async fn a_form_posted_after_the_expiry(t: Test) {
    let ana = ana(&t).await.id.to_string();
    let client = t.client();
    let jar = expired(&client).await;
    for (origin, status) in [
        ("https://railway.example", 200),
        ("https://evil.example", 403),
    ] {
        let posted = client
            .post("/home")
            .header("cookie", &jar.header("/home"))
            .header("host", "railway.example")
            .header("origin", origin)
            .body("application/x-www-form-urlencoded", "a=1")
            .unchecked()
            .await;
        assert_eq!(posted.status(), status, "{origin}");
        if status == 200 {
            assert_eq!(posted.text(), ana);
        }
    }
}

/// `without_renewal`: the refresh cookie at zeste-auth's routes alone, a
/// page anonymous once the access has expired.
#[zeste::test(app = with_cookies(Cookies::new().without_renewal()), seed = "../../seed.sql")]
async fn without_renewal(t: Test) {
    ana(&t).await;
    let client = t.client();
    let jar = expired(&client).await;
    assert_eq!(jar.named("zeste_refresh")[0].path, "/auth");
    assert_eq!(read(&client, &jar, "/home").await.text(), "nobody");
}
