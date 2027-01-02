//! A confirmed address apart from `is_active` (`AuthUser::CONFIRMED`):
//! what confirms it (the mailed link, a reset, a code, a new address), who
//! signs in before, and a blocked account, which nothing mailed opens
//! again; a user model without the column, whose `is_active` says both;
//! `.reset_without_password()`.

use super::*;
use zeste::Input;
use zeste::mail::MailTest;
use zeste_auth::{AuthUser, Cookies};

/// Sign-up, `railway()`'s, with `more`.
fn signs_up(more: impl FnOnce(Auth<User>) -> Auth<User>) -> zeste::Application {
    with(
        mailer(),
        more(Auth::new("test-secret").registration::<accounts_api::RegisterIn>()),
    )
}

/// `is_active` and `is_confirmed` of `name`.
async fn flags(db: &Db, name: &str) -> (bool, bool) {
    let sql = "SELECT is_active, is_confirmed FROM accounts_user WHERE username = $1";
    let rows: Vec<(bool, bool)> = db
        .query_sql(sql, &[SqlValue::Text(name.to_owned())])
        .await
        .unwrap();
    rows[0]
}

async fn set(db: &Db, name: &str, what: &str) {
    let sql = format!("UPDATE accounts_user SET {what} WHERE username = $1");
    db.execute_sql(&sql, &[SqlValue::Text(name.to_owned())])
        .await
        .unwrap();
}

/// The status and the body of a sign-in by a password.
async fn sign_in(client: &Client, name: &str, password: &str) -> (u16, Value) {
    let body = json!({ "username": name, "password": password });
    post(client, "/auth/token", body).await
}

/// The mails sent by `path` for `name`, forgotten since.
async fn mailed(t: &Test, path: &str, name: &str) -> Vec<String> {
    t.clear_mail();
    let (status, body) = post(&t.client(), path, json!({ "username": name })).await;
    assert_eq!((status, body), (200, json!({ "success": true })), "{path}");
    t.mail().iter().map(|mail| mail.text.clone()).collect()
}

#[zeste::test(app = signs_up(|auth| auth.cookies(Cookies::new().insecure())), seed = "../../seed.sql")]
async fn an_address_to_confirm(t: Test) {
    let client = t.client();
    post(&client, "/auth/register", zoe()).await;
    let token = after(&t.mail()[0].text, "token: ");
    assert_eq!(flags(&t.db, "zoe").await, (true, false));
    // Told why once the password is right, and only then.
    let (status, body) = sign_in(&client, "zoe", "zoe-password").await;
    assert_eq!((status, &body["code"]), (401, &json!("not_confirmed")));
    let (status, body) = sign_in(&client, "zoe", "wrong").await;
    assert_eq!((status, &body["code"]), (401, &Value::Null));
    let form = client
        .post("/auth/token")
        .body(
            "application/x-www-form-urlencoded",
            "username=zoe&password=zoe-password",
        )
        .header("host", "railway.example")
        .header("referer", "https://railway.example/sign-in")
        .unchecked()
        .await;
    assert_eq!(form.header("location"), Some("/sign-in?failed=unconfirmed"));
    // The mail again, to who lost it; then the link.
    let again = mailed(&t, "/auth/activate", "zoe").await;
    assert!(again[0].contains("to confirm your address"), "{again:?}");
    let body = json!({ "username": "zoe", "token": token });
    let (status, _) = post(&client, "/auth/activate/process", body).await;
    assert_eq!(status, 200);
    assert_eq!(flags(&t.db, "zoe").await, (true, true));
    assert_eq!(sign_in(&client, "zoe", "zoe-password").await.0, 200);
    // Confirmed: nothing more to mail.
    assert!(mailed(&t, "/auth/activate", "zoe").await.is_empty());
}

/// Blocked by the application: no mail, and the tokens of the mails sent
/// before do nothing.
#[zeste::test(app = signs_up(|auth| auth), seed = "../../seed.sql")]
async fn a_blocked_account_stays_blocked(t: Test) {
    let client = t.client();
    post(&client, "/auth/register", zoe()).await;
    let token = after(&t.mail()[0].text, "token: ");
    let code = after(&mailed(&t, "/auth/code", "zoe").await[0], "code is ");
    set(&t.db, "zoe", "is_active = false").await;
    for path in ["/auth/activate", "/auth/pwreset", "/auth/code"] {
        assert!(mailed(&t, path, "zoe").await.is_empty(), "{path}");
    }
    let code = code.trim_end_matches('.');
    for (path, body, refused) in [
        ("/auth/activate/process", json!({ "token": token }), 400),
        (
            "/auth/pwreset/process",
            json!({ "token": token, "password": "a-new-password" }),
            400,
        ),
        ("/auth/code/token", json!({ "code": code }), 401),
    ] {
        let mut body = body;
        body["username"] = json!("zoe");
        assert_eq!(post(&client, path, body).await.0, refused, "{path}");
    }
    assert_eq!(flags(&t.db, "zoe").await, (false, false));
}

/// Someone signs up with another's address; its owner signs in by a code:
/// the account is theirs, and the stranger's password opens nothing.
#[zeste::test(app = signs_up(|auth| auth), seed = "../../seed.sql")]
async fn a_code_confirms_and_the_unproved_password_goes(t: Test) {
    let client = t.client();
    post(&client, "/auth/register", zoe()).await;
    let text = mailed(&t, "/auth/code", "zoe@railway.example").await;
    let code = after(&text[0], "code is ");
    let body = json!({ "username": "zoe", "code": code.trim_end_matches('.') });
    let (status, _) = post(&client, "/auth/code/token", body).await;
    assert_eq!(status, 200);
    assert_eq!(flags(&t.db, "zoe").await, (true, true));
    assert_eq!(sign_in(&client, "zoe", "zoe-password").await.0, 401);
    // A password of their own, by a reset.
    let text = mailed(&t, "/auth/pwreset", "zoe").await;
    let token = after(&text[0], "token: ");
    let body = json!({ "username": "zoe", "token": token, "password": "a-new-password" });
    let (status, _) = post(&client, "/auth/pwreset/process", body).await;
    assert_eq!(status, 200);
    assert_eq!(sign_in(&client, "zoe", "a-new-password").await.0, 200);
    // Confirmed already: a code leaves the password.
    let text = mailed(&t, "/auth/code", "zoe").await;
    let code = after(&text[0], "code is ");
    let body = json!({ "username": "zoe", "code": code.trim_end_matches('.') });
    assert_eq!(post(&client, "/auth/code/token", body).await.0, 200);
    assert_eq!(sign_in(&client, "zoe", "a-new-password").await.0, 200);
}

#[zeste::test(app = signs_up(|auth| auth), seed = "../../seed.sql")]
async fn a_reset_confirms(t: Test) {
    let client = t.client();
    post(&client, "/auth/register", zoe()).await;
    let text = mailed(&t, "/auth/pwreset", "zoe").await;
    let token = after(&text[0], "token: ");
    let body = json!({ "username": "zoe", "token": token, "password": "a-new-password" });
    let (status, _) = post(&client, "/auth/pwreset/process", body).await;
    assert_eq!(status, 200);
    assert_eq!(flags(&t.db, "zoe").await, (true, true));
}

/// `.unconfirmed_sign_in()`: the password serves before the address is
/// confirmed, so a code that confirms it leaves it.
#[zeste::test(app = signs_up(Auth::unconfirmed_sign_in), seed = "../../seed.sql")]
async fn unconfirmed_accounts_let_in(t: Test) {
    let client = t.client();
    post(&client, "/auth/register", zoe()).await;
    assert_eq!(sign_in(&client, "zoe", "zoe-password").await.0, 200);
    let text = mailed(&t, "/auth/code", "zoe").await;
    let code = after(&text[0], "code is ");
    let body = json!({ "username": "zoe", "code": code.trim_end_matches('.') });
    assert_eq!(post(&client, "/auth/code/token", body).await.0, 200);
    assert_eq!(flags(&t.db, "zoe").await, (true, true));
    assert_eq!(sign_in(&client, "zoe", "zoe-password").await.0, 200);
}

/// A superuser made on the command line signs in at once, where an account
/// is to confirm unless it is said: no mail was sent to answer.
#[zeste::test(app = signs_up(|auth| auth), seed = "../../seed.sql")]
async fn a_superuser_made_by_the_command_is_confirmed(t: Test) {
    let to_confirm = "ALTER TABLE accounts_user ALTER is_confirmed SET DEFAULT false";
    t.db.execute_sql(to_confirm, &[]).await.unwrap();
    let args = ["--noinput", "--username", "admin"];
    let made = t
        .command("createsuperuser", args)
        .variable("ZESTE_SUPERUSER_PASSWORD", "admin-password")
        .await;
    assert_eq!(made, Ok(()));
    assert_eq!(flags(&t.db, "admin").await, (true, true));
    let (status, _) = sign_in(&t.client(), "admin", "admin-password").await;
    assert_eq!(status, 200);
}

/// A new address, confirmed by the mail sent to it, is said so.
#[zeste::test(app = railway(), seed = "../../seed.sql")]
async fn a_new_address_is_confirmed(t: Test) {
    t.user("ana")
        .email("ana@railway.example")
        .password("ana-password")
        .await;
    let client = t.client().sign_in("ana", "ana-password").await;
    set(&t.db, "ana", "is_confirmed = false").await;
    let body = json!({ "email": "ana@elsewhere.example" });
    client.patch("/auth/me").json(&body).await;
    let token = after(&t.mail()[0].text, "token: ");
    let (status, _) = post(&client, "/auth/email/confirm", json!({ "token": token })).await;
    assert_eq!(status, 200);
    assert_eq!(flags(&t.db, "ana").await, (true, true));
}

/// An account without a password (an import): a reset is mailed with
/// `.reset_without_password()` alone, its token used once.
#[zeste::test(app = signs_up(Auth::reset_without_password), seed = "../../seed.sql")]
async fn a_reset_gives_a_first_password(t: Test) {
    for (name, hash) in [("ana", ""), ("ben", "!unusable")] {
        t.user(name).email(&format!("{name}@railway.example")).await;
        set(&t.db, name, &format!("password = '{hash}'")).await;
        // Without the option: the same answer, no mail.
        let plain = signs_up(|auth| auth);
        let state = plain.state(t.db.clone());
        let client = Client::with_state(&plain, state);
        t.clear_mail();
        post(&client, "/auth/pwreset", json!({ "username": name })).await;
        assert!(t.mail().is_empty());
        let text = mailed(&t, "/auth/pwreset", name).await;
        let token = after(&text[0], "token: ");
        let body = json!({ "username": name, "token": token, "password": "a-new-password" });
        let process = "/auth/pwreset/process";
        let (status, _) = post(&t.client(), process, body.clone()).await;
        assert_eq!(status, 200, "{name}");
        assert_eq!(sign_in(&t.client(), name, "a-new-password").await.0, 200);
        assert_eq!(post(&t.client(), process, body).await.0, 400, "{name}");
    }
}

/// The same table read by a model that does not say its confirmed
/// address: `is_active` says both, as in Django's applications.
#[derive(Debug, Clone, Model)]
#[model(table = "accounts_user")]
pub struct Plain {
    pub id: PlainId,
    pub username: String,
    pub email: Option<String>,
    pub password: String,
    pub is_active: bool,
}

impl AuthUser for Plain {
    const LAST_LOGIN: Option<&'static str> = None;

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

#[derive(Debug, Input)]
#[input(model = Plain)]
pub struct PlainIn {
    #[input(max_length = 150)]
    pub username: Option<String>,
    #[input(max_length = 254)]
    pub email: Option<String>,
}

fn plain() -> zeste::Application {
    let auth = Auth::<Plain>::new("test-secret").iterations(ITERATIONS);
    sample::bare_app()
        .with(mailer())
        .with(auth.registration::<PlainIn>())
}

#[zeste::test(app = plain(), seed = "../../seed.sql")]
async fn without_the_column_is_active_says_both(t: Test) {
    let client = t.client();
    post(&client, "/auth/register", zoe()).await;
    assert!(!flags(&t.db, "zoe").await.0);
    assert_eq!(sign_in(&client, "zoe", "zoe-password").await.0, 401);
    // The link, then, once blocked, a reset: active each time.
    let token = after(&t.mail()[0].text, "token: ");
    let body = json!({ "username": "zoe", "token": token });
    post(&client, "/auth/activate/process", body).await;
    assert_eq!(sign_in(&client, "zoe", "zoe-password").await.0, 200);
    set(&t.db, "zoe", "is_active = false").await;
    let text = mailed(&t, "/auth/pwreset", "zoe").await;
    let token = after(&text[0], "token: ");
    let body = json!({ "username": "zoe", "token": token, "password": "a-new-password" });
    post(&client, "/auth/pwreset/process", body).await;
    assert_eq!(sign_in(&client, "zoe", "a-new-password").await.0, 200);
}

/// A column of the model that is not a `bool`.
#[derive(Debug, Clone, Model)]
#[model(table = "wrong_user")]
pub struct Wrong {
    pub id: WrongId,
    pub username: String,
    pub password: String,
    pub confirmed: String,
}

impl AuthUser for Wrong {
    const CONFIRMED: Option<&'static str> = Some("confirmed");

    fn username(&self) -> &str {
        &self.username
    }
    fn password_hash(&self) -> &str {
        &self.password
    }
    fn email(&self) -> Option<&str> {
        None
    }
}

#[test]
fn check_says_what_the_column_needs() {
    let ours = |warnings: Vec<String>| -> Vec<String> {
        let ours = warnings.into_iter();
        ours.filter(|w| w.starts_with("zeste_auth")).collect()
    };
    let warned = ours(plain().plugin_warnings());
    assert_eq!(warned.len(), 1, "{warned:?}");
    assert!(warned[0].contains("lets a blocked account activate itself again"));
    assert!(ours(railway().plugin_warnings()).is_empty());
    let unverified = with(
        mailer(),
        Auth::new("s").me::<accounts_api::MeOut, accounts_api::MeIn>(),
    );
    let warned = ours(unverified.plugin_warnings());
    assert_eq!(warned.len(), 1, "{warned:?}");
    assert!(warned[0].contains(".verify_email()"), "{warned:?}");
    let domain = zeste::migrations::Domain::new(
        "wrong",
        "migrations",
        vec![zeste::schema::Table::of::<Wrong>()],
    );
    let wrong = zeste::Application::new("Wrong", "0")
        .models(domain)
        .with(Auth::<Wrong>::new("s").without_codes().without_reset());
    assert_eq!(
        wrong.plugin_problems(),
        [
            "zeste_auth: the user model `wrong_user` says its confirmed address is in `confirmed` \
             (AuthUser::CONFIRMED), and the column is a `text`, not a `bool`"
        ]
    );
}
