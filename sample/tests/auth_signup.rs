//! zeste-auth's sign-up (`.registration::<In>()`, `POST /auth/register`)
//! and email verification (`.verify_email()`, `POST /auth/email/confirm`),
//! the mails' templates and their links (`.links(..)`), each off by
//! default, the OpenAPI document and `zeste check`.

use std::sync::Mutex;

use accounts_models::User;
use serde_json::{Value, json};
use zeste::mail::{Mailer, Memory};
use zeste::prelude::*;
use zeste::testing::{Client, Test};
use zeste_auth::{Auth, Links};

#[path = "auth_signup/confirmed.rs"]
mod confirmed;
#[path = "auth_signup/page.rs"]
mod page;

/// Few iterations: a debug build hashes slowly.
const ITERATIONS: u32 = 1000;

fn mailer() -> Mailer {
    Mailer::new(Memory::new()).from("The railway <noreply@railway.example>")
}

fn with(mailer: Mailer, auth: Auth<User>) -> zeste::Application {
    sample::bare_app().with(mailer).with(
        auth.iterations(ITERATIONS)
            .groups(accounts_models::auth_groups()),
    )
}

/// As the sample has it: sign-up by the accounts' `RegisterIn`, `/auth/me`
/// by its `MeOut` and `MeIn`, a new address confirmed.
fn railway() -> zeste::Application {
    with(
        mailer(),
        Auth::new("test-secret")
            .me::<accounts_api::MeOut, accounts_api::MeIn>()
            .registration::<accounts_api::RegisterIn>()
            .verify_email(),
    )
}

async fn post(client: &Client, path: &str, body: Value) -> (u16, Value) {
    let answer = client.post(path).json(&body).await;
    (answer.status(), answer.json())
}

/// What follows `marker` in a mail's text, to the end of its word.
fn after(text: &str, marker: &str) -> String {
    text.split(marker)
        .nth(1)
        .unwrap_or_else(|| panic!("no {marker:?} in {text}"))
        .split_whitespace()
        .next()
        .unwrap()
        .to_owned()
}

fn zoe() -> Value {
    json!({ "username": "zoe", "email": "zoe@railway.example", "password": "zoe-password" })
}

// ANCHOR: sign_up
#[zeste::test(app = railway(), seed = "../seed.sql")]
async fn sign_up_then_activation_then_sign_in(t: Test) {
    let (status, body) = post(&t.client(), "/auth/register", zoe()).await;
    assert_eq!(
        (status, body),
        (201, json!({ "detail": "Verification e-mail sent." }))
    );
    // To confirm until the token comes back: no sign-in.
    let (status, _) = post(
        &t.client(),
        "/auth/token",
        json!({ "username": "zoe", "password": "zoe-password" }),
    )
    .await;
    assert_eq!(status, 401);
    // The mail, to the address given, with the token.
    let mails = t.mail();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, ["zoe@railway.example"]);
    assert_eq!(mails[0].subject, "Your new account");
    assert_eq!(mails[0].tags, ["auth_register"]);
    let token = after(&mails[0].text, "token: ");
    let (status, body) = post(
        &t.client(),
        "/auth/activate/process",
        json!({ "username": "zoe", "token": token }),
    )
    .await;
    assert_eq!((status, body), (200, json!({ "success": true })));
    let client = t.client().sign_in("zoe", "zoe-password").await;
    let me = client.get("/auth/me").await.json();
    assert_eq!(me["username"], "zoe");
    assert_eq!(me["email"], "zoe@railway.example");
}
// ANCHOR_END: sign_up

#[zeste::test(app = railway(), seed = "../seed.sql")]
async fn the_input_says_what_is_written(t: Test) {
    // Its fields only: not a flag sent along.
    let mut body = zoe();
    body["is_staff"] = json!(true);
    body["is_confirmed"] = json!(true);
    body["home_station"] = json!(1);
    let (status, _) = post(&t.client(), "/auth/register", body).await;
    assert_eq!(status, 201);
    let rows: Vec<(bool, bool, Option<i64>, String)> =
        t.db.query_sql(
            "SELECT is_staff, is_confirmed, CAST(home_station_id AS bigint), password \
             FROM accounts_user WHERE username = 'zoe'",
            &[],
        )
        .await
        .unwrap();
    let (staff, confirmed, station, password) = rows[0].clone();
    assert_eq!((staff, confirmed, station), (false, false, Some(1)));
    assert!(password.starts_with("pbkdf2_sha256$"), "{password}");
}

#[zeste::test(app = railway(), seed = "../seed.sql")]
async fn a_name_or_an_address_taken_is_said(t: Test) {
    t.user("ana")
        .email("ana@railway.example")
        .password("ana-password")
        .await;
    // Either one, but for case, as a sign-in reads them.
    let (status, body) = post(
        &t.client(),
        "/auth/register",
        json!({ "username": "ANA", "email": "Ana@Railway.example", "password": "zoe-password" }),
    )
    .await;
    assert_eq!(status, 400);
    assert_eq!(
        body,
        json!({
            "username": ["A user with that username already exists."],
            "email": ["A user with that email address already exists."],
        })
    );
    // With the input's own errors, together.
    let (status, body) = post(
        &t.client(),
        "/auth/register",
        json!({ "username": "ana", "email": "zoe@railway.example", "password": "zoe-password", "home_station": 999 }),
    )
    .await;
    assert_eq!(status, 400);
    assert_eq!(
        body,
        json!({
            "username": ["A user with that username already exists."],
            "home_station": ["Invalid pk \"999\" - object does not exist."],
        })
    );
    assert!(t.mail().is_empty());
}

#[zeste::test(app = railway(), seed = "../seed.sql")]
async fn the_password_and_the_input_are_checked(t: Test) {
    let (status, body) = post(
        &t.client(),
        "/auth/register",
        json!({ "username": "zoe", "email": "zoe@railway.example", "password": "short" }),
    )
    .await;
    assert_eq!(status, 400);
    assert_eq!(
        body,
        json!({ "password": ["This password is too short. It must contain at least 8 characters."] })
    );
    // Nothing sent: each required field, the address too (it is mailed).
    let (status, body) = post(&t.client(), "/auth/register", json!({})).await;
    assert_eq!(status, 400);
    assert_eq!(
        body,
        json!({
            "email": ["This field is required."],
            "password": ["This field is required."],
            "username": ["This field is required."],
        })
    );
    // The input's checks: its validator, its lengths.
    let (status, body) = post(
        &t.client(),
        "/auth/register",
        json!({ "username": "zoe z", "email": "a".repeat(300), "password": "zoe-password" }),
    )
    .await;
    assert_eq!(status, 400);
    assert_eq!(
        body["username"],
        json!([
            "Enter a valid username. This value may contain only letters, numbers, and @/./+/-/_ characters."
        ])
    );
    assert!(body["email"][0].is_string(), "{body}");
    let count: Vec<(i64,)> =
        t.db.query_sql(
            "SELECT count(*) FROM accounts_user WHERE username LIKE 'zoe%'",
            &[],
        )
        .await
        .unwrap();
    assert_eq!(count[0].0, 0);
    assert!(t.mail().is_empty());
}

#[zeste::test(app = railway(), seed = "../seed.sql")]
async fn sign_ups_are_limited(t: Test) {
    let (status, _) = post(&t.client(), "/auth/register", zoe()).await;
    assert_eq!(status, 201);
    // Five a minute per address: the next ones are taken, then refused.
    for _ in 0..4 {
        let (status, _) = post(&t.client(), "/auth/register", zoe()).await;
        assert_eq!(status, 400);
    }
    let (status, body) = post(&t.client(), "/auth/register", zoe()).await;
    assert_eq!(status, 429);
    // DRF's words, as the throttle's.
    let detail = body["detail"].as_str().unwrap();
    assert!(
        detail.starts_with("Request was throttled. Expected available in "),
        "{detail}"
    );
}

// A user model of the test's, on the sample's table, whose model hook
// sees a creation: `POST /auth/register` runs the model's hooks.
static CREATED: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[zeste::with_fields(zeste_auth::user_base)]
#[derive(Debug, Clone, Model)]
#[model(table = "accounts_user", hooks(Remember))]
pub struct Hooked {
    pub id: i64,
    #[column(max_length = 150, unique)]
    pub username: String,
    #[column(max_length = 254)]
    pub email: Option<String>,
}

pub struct Remember;

impl zeste::db::hooks::ModelHook<Hooked> for Remember {
    async fn inserted(_: &Db, new: &Hooked) -> Result<(), zeste::db::Error> {
        CREATED
            .lock()
            .unwrap()
            .push(format!("{} active: {}", new.username, new.is_active));
        Ok(())
    }
}

impl zeste_auth::AuthUser for Hooked {
    fn username(&self) -> &str {
        &self.username
    }
    fn password_hash(&self) -> &str {
        &self.password
    }
    fn email(&self) -> Option<&str> {
        self.email.as_deref()
    }
    fn is_active(&self) -> bool {
        self.is_active
    }
}

#[derive(Debug, zeste::Input)]
#[input(model = Hooked)]
pub struct HookedIn {
    #[input(max_length = 150)]
    pub username: Option<String>,
    #[input(max_length = 254)]
    pub email: Option<Option<String>>,
}

fn hooked() -> zeste::Application {
    sample::bare_app().with(mailer()).with(
        Auth::<Hooked>::new("test-secret")
            .iterations(ITERATIONS)
            .without_codes()
            .without_reset()
            .registration::<HookedIn>(),
    )
}

#[zeste::test(app = hooked(), seed = "../seed.sql")]
async fn sign_up_runs_the_models_hooks(t: Test) {
    let (status, _) = post(&t.client(), "/auth/register", zoe()).await;
    assert_eq!(status, 201);
    assert!(
        CREATED
            .lock()
            .unwrap()
            .contains(&"zoe active: false".to_owned())
    );
}

// ANCHOR: links
/// The railway's, its mails linking to its front end, the sign-up's mail
/// its own.
fn linked() -> zeste::Application {
    with(
        mailer().template(
            "auth_register",
            "Welcome aboard, {{ user.username }}",
            "Open {{ link }} to start travelling.",
            None,
        ),
        Auth::new("test-secret")
            .registration::<accounts_api::RegisterIn>()
            .links(
                Links::base("https://railway.example/app")
                    .reset("https://railway.example/app/#/password/{uid}/{token}"),
            ),
    )
}
// ANCHOR_END: links

#[zeste::test(app = linked(), seed = "../seed.sql")]
async fn the_mails_link_to_the_front_end(t: Test) {
    let (status, _) = post(&t.client(), "/auth/register", zoe()).await;
    assert_eq!(status, 201);
    // The application's template of the same name, given the link.
    let mail = &t.mail()[0];
    assert_eq!(mail.subject, "Welcome aboard, zoe");
    let link = after(&mail.text, "Open ");
    let token = link
        .strip_prefix("https://railway.example/app/activate?username=zoe&token=")
        .unwrap_or_else(|| panic!("{link}"));
    let (status, _) = post(
        &t.client(),
        "/auth/activate/process",
        json!({ "username": "zoe", "token": token }),
    )
    .await;
    assert_eq!(status, 200);
    // The plugin's own templates link too: a pattern of the application's,
    // the values encoded; the code below the base.
    t.clear_mail();
    post(&t.client(), "/auth/pwreset", json!({ "username": "zoe" })).await;
    let text = &t.mail()[0].text;
    let id: Vec<(i64,)> =
        t.db.query_sql(
            "SELECT CAST(id AS bigint) FROM accounts_user WHERE username = 'zoe'",
            &[],
        )
        .await
        .unwrap();
    let token = after(text, "token: ");
    assert_eq!(
        after(text, "Or open "),
        format!("https://railway.example/app/#/password/{}/{token}", id[0].0)
    );
    t.clear_mail();
    post(&t.client(), "/auth/code", json!({ "username": "zoe" })).await;
    let text = &t.mail()[0].text;
    let code = after(text, "code is ");
    let code = code.trim_end_matches('.');
    assert_eq!(
        after(text, "Or open "),
        format!("https://railway.example/app/signin/code?username=zoe&code={code}")
    );
}

#[zeste::test(app = railway(), seed = "../seed.sql")]
async fn without_links_a_mail_carries_its_token(t: Test) {
    post(&t.client(), "/auth/register", zoe()).await;
    let text = &t.mail()[0].text;
    assert!(!text.contains("Or open"), "{text}");
    assert!(text.contains("token: "), "{text}");
}

// ANCHOR: verify_email
#[zeste::test(app = railway(), seed = "../seed.sql")]
async fn a_new_address_waits_for_its_confirmation(t: Test) {
    t.user("ana")
        .email("ana@railway.example")
        .password("ana-password")
        .await;
    let client = t.client().sign_in("ana", "ana-password").await;
    let answer = client
        .patch("/auth/me")
        .json(&json!({ "email": "ana@elsewhere.example", "home_station": 1 }))
        .await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    // The other fields are written; the address stays until confirmed.
    assert_eq!(answer.json()["email"], "ana@railway.example");
    assert_eq!(answer.json()["home_station"], 1);
    // The mail goes to the new address.
    let mail = &t.mail()[0];
    assert_eq!(mail.to, ["ana@elsewhere.example"]);
    assert_eq!(mail.tags, ["auth_email_confirm"]);
    let token = after(&mail.text, "token: ");
    // The old address still signs in and is still mailed.
    let (status, _) = post(
        &t.client(),
        "/auth/token",
        json!({ "username": "ana@railway.example", "password": "ana-password" }),
    )
    .await;
    assert_eq!(status, 200);
    // A wrong token: refused.
    let (status, body) = post(
        &t.client(),
        "/auth/email/confirm",
        json!({ "token": "nope" }),
    )
    .await;
    assert_eq!(
        (status, body),
        (400, json!({ "token": ["Invalid or expired token."] }))
    );
    // The token, from anyone (a link opened in a browser).
    let (status, body) = post(
        &t.client(),
        "/auth/email/confirm",
        json!({ "token": token }),
    )
    .await;
    assert_eq!(
        (status, body),
        (
            200,
            json!({ "detail": "ok", "email": "ana@elsewhere.example" })
        )
    );
    assert_eq!(
        client.get("/auth/me").await.json()["email"],
        "ana@elsewhere.example"
    );
    // Used once.
    let (status, _) = post(
        &t.client(),
        "/auth/email/confirm",
        json!({ "token": token }),
    )
    .await;
    assert_eq!(status, 400);
}
// ANCHOR_END: verify_email

#[zeste::test(app = railway(), seed = "../seed.sql")]
async fn an_expired_or_taken_address_is_refused(t: Test) {
    t.user("ana")
        .email("ana@railway.example")
        .password("ana-password")
        .await;
    let client = t.client().sign_in("ana", "ana-password").await;
    // Bob's (the seed's): refused at once, nothing written, nothing sent.
    let answer = client
        .patch("/auth/me")
        .json(&json!({ "email": "BOB@railway.example", "home_station": 1 }))
        .await;
    assert_eq!(answer.status(), 400);
    assert_eq!(
        answer.json(),
        json!({ "email": ["A user with that email address already exists."] })
    );
    assert_eq!(
        client.get("/auth/me").await.json()["home_station"],
        Value::Null
    );
    assert!(t.mail().is_empty());
    // Expired: refused.
    client
        .patch("/auth/me")
        .json(&json!({ "email": "ana@elsewhere.example" }))
        .await;
    let token = after(&t.mail()[0].text, "token: ");
    t.db.execute_sql(
        "UPDATE zeste_auth_email SET expires = now() - interval '1 minute'",
        &[],
    )
    .await
    .unwrap();
    let (status, _) = post(
        &t.client(),
        "/auth/email/confirm",
        json!({ "token": token }),
    )
    .await;
    assert_eq!(status, 400);
    // Taken between the change and the confirmation: refused.
    t.clear_mail();
    client
        .patch("/auth/me")
        .json(&json!({ "email": "dan@railway.example" }))
        .await;
    let token = after(&t.mail()[0].text, "token: ");
    t.user("dan").email("dan@railway.example").await;
    let (status, body) = post(
        &t.client(),
        "/auth/email/confirm",
        json!({ "token": token }),
    )
    .await;
    assert_eq!(
        (status, body),
        (
            400,
            json!({ "email": ["A user with that email address already exists."] })
        )
    );
    assert_eq!(
        client.get("/auth/me").await.json()["email"],
        "ana@railway.example"
    );
    // The same address but for case, or none: written at once.
    let answer = client
        .patch("/auth/me")
        .json(&json!({ "email": "ANA@railway.example" }))
        .await;
    assert_eq!(answer.json()["email"], "ANA@railway.example");
    let answer = client
        .patch("/auth/me")
        .json(&json!({ "email": null }))
        .await;
    assert_eq!(answer.json()["email"], Value::Null);
}

/// Both off: the sample's plugin before them.
fn off() -> zeste::Application {
    with(
        mailer(),
        Auth::new("test-secret").me::<accounts_api::MeOut, accounts_api::MeIn>(),
    )
}

#[zeste::test(app = off(), seed = "../seed.sql")]
async fn off_by_default(t: Test) {
    t.user("ana")
        .email("ana@railway.example")
        .password("ana-password")
        .await;
    for path in ["/auth/register", "/auth/email/confirm"] {
        let answer = t.client().post(path).json(&json!({})).unchecked().await;
        assert_eq!(answer.status(), 404, "{path}");
    }
    // An address is written as sent.
    let client = t.client().sign_in("ana", "ana-password").await;
    let answer = client
        .patch("/auth/me")
        .json(&json!({ "email": "ana@elsewhere.example" }))
        .await;
    assert_eq!(answer.json()["email"], "ana@elsewhere.example");
    assert!(t.mail().is_empty());
    let paths = t.app.openapi()["paths"].clone();
    assert!(paths.get("/auth/register").is_none());
    assert!(paths.get("/auth/email/confirm").is_none());
}

#[test]
fn the_document_describes_them() {
    let document = railway().openapi();
    let register = &document["paths"]["/auth/register"]["post"];
    assert_eq!(register["x-allowed"], json!(["anyone"]));
    assert!(register["responses"]["201"].is_object());
    assert!(register["responses"]["200"].is_null());
    assert!(register["responses"]["429"].is_object());
    let body = &register["requestBody"]["content"]["application/json"]["schema"]["allOf"];
    assert_eq!(body[0]["$ref"], "#/components/schemas/RegisterIn");
    assert_eq!(body[1]["required"], json!(["password"]));
    let confirm = &document["paths"]["/auth/email/confirm"]["post"];
    assert_eq!(confirm["x-allowed"], json!(["anyone"]));
    let me = &document["paths"]["/auth/me"]["patch"];
    assert!(
        me["description"]
            .as_str()
            .unwrap()
            .contains("/auth/email/confirm")
    );
    // The trailing slash, as every route; `zeste routes`.
    let document = railway()
        .trailing_slash(zeste::api::TrailingSlash::Always)
        .openapi();
    assert!(document["paths"]["/auth/register/"].is_object());
    assert!(document["paths"]["/auth/email/confirm/"].is_object());
    let routes = zeste::cli::routes(&railway());
    for line in ["/auth/register", "/auth/email/confirm"] {
        assert!(routes.contains(line), "{routes}");
    }
}

#[test]
fn check_says_what_they_need() {
    // A mailer.
    let app = sample::bare_app().with(
        Auth::<User>::new("s")
            .without_codes()
            .without_reset()
            .me::<accounts_api::MeOut, accounts_api::MeIn>()
            .registration::<accounts_api::RegisterIn>()
            .verify_email(),
    );
    assert_eq!(
        zeste::testing::problems(&app)
            .into_iter()
            .filter(|p| p.starts_with("zeste_auth"))
            .collect::<Vec<_>>(),
        [
            "zeste_auth: sign-up (.registration::<In>()), email verification (.verify_email()) \
             send mails, and the application has no zeste::mail::Mailer: add one \
             (`.with(Mailer::from_env()?)`), or leave them out"
        ]
    );
    // `/me` to change an address at; links that carry their token.
    let app = with(
        mailer(),
        Auth::new("s").verify_email().links(
            Links::new()
                .register("https://x.example/{token}")
                .email_confirm("https://x.example/?t={tokn}"),
        ),
    );
    assert_eq!(
        app.plugin_problems(),
        [
            "zeste_auth: the link `Links::email_confirm(\"https://x.example/?t={tokn}\")` names \
             `{tokn}`, which a link cannot carry: {token}, {username}, {uid}, {email}",
            "zeste_auth: the link `Links::email_confirm(\"https://x.example/?t={tokn}\")` does not \
             carry {token}: the page it opens could not use it",
            "zeste_auth: email verification (.verify_email()) checks the address a user changes \
             at PATCH /me, and there is none: add `.me::<Out, In>()`",
        ]
    );
    assert!(railway().plugin_problems().is_empty());
}
