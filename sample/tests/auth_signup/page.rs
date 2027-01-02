//! Signing up from a site: a page's own handler
//! (`zeste_auth::pages::sign_up`), which shows a refused form again as it
//! was typed; and a page's form posted to `POST /auth/register`.

use super::*;
use zeste::pages::{FormState, Html, Page, PageCall, PageError, Pages};
use zeste_auth::Cookies;

// ANCHOR: sign_up
#[zeste::template("sign_up.html")]
struct SignUpPage {
    form: FormState,
}

async fn new_account(_page: PageCall) -> Result<Html, PageError> {
    Html::of(SignUpPage {
        form: FormState::new(),
    })
}

// ANCHOR: posted
async fn sign_up(page: PageCall) -> Result<Html, PageError> {
    match zeste_auth::pages::sign_up(&page).await? {
        Ok(_) => Ok(Html::redirect("/check-your-mail").status(303)),
        Err(form) => Ok(Html::of(SignUpPage { form })?.status(422)),
    }
}
// ANCHOR_END: posted
// ANCHOR_END: sign_up

fn pages() -> Pages {
    Pages::new()
        .page(Page::get("sign_up").every_path("sign-up").to(new_account))
        .page(Page::post("signed_up").every_path("sign-up").to(sign_up))
}

fn site() -> zeste::Application {
    with(
        mailer(),
        Auth::new("test-secret")
            .cookies(Cookies::new().insecure())
            .registration::<accounts_api::RegisterIn>(),
    )
    .with(pages())
}

/// A form as a browser on the site posts it.
async fn form(client: &Client, path: &str, body: &str) -> zeste::testing::Response {
    client
        .post(path)
        .body("application/x-www-form-urlencoded", body)
        .header("host", "railway.example")
        .header("origin", "https://railway.example")
        .header("referer", "https://railway.example/sign-up?from=home")
        .unchecked()
        .await
}

#[zeste::test(app = site(), seed = "../../seed.sql")]
async fn a_refused_page_keeps_what_was_typed(t: Test) {
    let client = t.client();
    // A password too short: the rest is still there, not the password.
    let refused = form(
        &client,
        "/sign-up",
        "username=zoe&email=zoe%40railway.example&password=short",
    )
    .await;
    assert_eq!(refused.status(), 422);
    let html = refused.text();
    assert!(
        html.contains(r#"name="username" value="zoe""#)
            && html.contains(r#"value="zoe@railway.example""#),
        "{html}"
    );
    assert!(html.contains("This password is too short."), "{html}");
    assert!(!html.contains(r#""short""#), "{html}");
    assert_eq!(t.mail().len(), 0);
    // Every refusal at once: the input's and the plugin's.
    let refused = form(&client, "/sign-up", "username=z*e&password=zoe-password").await;
    let html = refused.text();
    assert!(html.contains("Enter a valid username."), "{html}");
    assert!(html.contains("This field is required."), "{html}");
}

#[zeste::test(app = site(), seed = "../../seed.sql")]
async fn a_page_signs_up(t: Test) {
    let client = t.client();
    client.get("/sign-up").await.assert_status(200);
    // A station: a form's text read as the key's type.
    let done = form(
        &client,
        "/sign-up",
        "username=zoe&email=zoe%40railway.example&password=zoe-password&home_station=1",
    )
    .await;
    assert_eq!(done.status(), 303, "{}", done.text());
    assert_eq!(done.header("location"), Some("/check-your-mail"));
    let token = after(&t.mail()[0].text, "token: ");
    let (status, _) = post(
        &client,
        "/auth/activate/process",
        json!({ "username": "zoe", "token": token }),
    )
    .await;
    assert_eq!(status, 200);
    client.sign_in("zoe", "zoe-password").await;
}

/// The limit on the mails: an error of the form, what was typed kept.
#[zeste::test(app = site(), seed = "../../seed.sql")]
async fn too_many_sign_ups_are_the_form_again(t: Test) {
    let client = t.client();
    let body = "username=zoe&email=zoe%40railway.example&password=short";
    for _ in 0..5 {
        form(&client, "/sign-up", body).await;
    }
    let html = form(&client, "/sign-up", body).await.text();
    assert!(html.contains("Request was throttled."), "{html}");
    assert!(html.contains(r#"value="zoe""#), "{html}");
}

/// A page that signs up without `.registration(..)`: the 500 page.
#[zeste::test(app = with(mailer(), Auth::new("s")).with(pages()), seed = "../../seed.sql")]
async fn without_a_registration_it_is_a_failure(t: Test) {
    let answer = form(&t.client(), "/sign-up", "username=zoe").await;
    assert_eq!(answer.status(), 500);
}

/// The plugin's own route, by a page's form: to `next`, or back with the
/// fields refused.
#[zeste::test(app = site(), seed = "../../seed.sql")]
async fn a_form_posted_to_register(t: Test) {
    let client = t.client();
    let refused = form(
        &client,
        "/auth/register",
        "username=zoe&password=short&next=%2Fwelcome",
    )
    .await;
    assert_eq!(refused.status(), 303);
    assert_eq!(
        refused.header("location"),
        Some("/sign-up?from=home&failed=invalid&fields=email,password")
    );
    let done = form(
        &client,
        "/auth/register",
        "username=zoe&email=zoe%40railway.example&password=zoe-password&home_station=1\
         &next=%2Fwelcome",
    )
    .await;
    assert_eq!(
        (done.status(), done.header("location")),
        (303, Some("/welcome"))
    );
    assert_eq!(t.mail().len(), 1);
}
