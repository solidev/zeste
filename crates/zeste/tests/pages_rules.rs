//! Who may read a page, and how often: a page for the signed-in, the
//! anonymous sent to the sign-in page with the path they asked for; a
//! page for the staff, a 403 for the others; a form throttled, a 429;
//! what `zeste routes` and `zeste check` say of them. On PostgreSQL. The
//! book's "Users and rights" quotes it.
#![cfg(all(feature = "testing", feature = "pages", feature = "cli"))]

use zeste::api::{Identity, Who};
use zeste::pages::{Html, Page, PageCall, PageError, Pages};
use zeste::testing::Client;

async fn text(page: PageCall) -> Result<Html, PageError> {
    Html::of(format!("the page {}", page.name()))
}

// ANCHOR: site
fn site() -> Pages {
    Pages::new()
        .page(Page::get("sign_in").every_path("connexion").to(text))
        .page(
            Page::get("loans")
                .every_path("mes-prets")
                .allow(Who::Authenticated)
                .to(text),
        )
        .page(
            Page::get("stock")
                .every_path("stock")
                .allow(Who::Staff)
                .to(text),
        )
        .page(
            Page::post("contact")
                .every_path("contact")
                .throttle("2/hour")
                .to(text),
        )
        // An anonymous reader a page refuses: to the sign-in page.
        .sign_in("sign_in")
}
// ANCHOR_END: site

fn user(id: i64, is_staff: bool) -> Identity {
    Identity {
        id: id.into(),
        is_staff,
        ..Default::default()
    }
}

#[tokio::test]
async fn pages_for_some_readers() {
    let app = zeste::Application::new("Library", "1").with(site());
    let Some(db) = zeste::testing::fresh_schema(&app, "pages_rules").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let anonymous = client.get("/mes-prets?tri=date").unchecked().await;
    assert_eq!(anonymous.status(), 302);
    assert_eq!(
        anonymous.header("location"),
        Some("/connexion?next=%2Fmes-prets%3Ftri%3Ddate")
    );
    let member = client.as_identity(user(7, false));
    assert_eq!(
        member.get("/mes-prets").unchecked().await.text(),
        "the page loans"
    );
    assert_eq!(member.get("/stock").unchecked().await.status(), 403);
    let librarian = client.as_identity(user(8, true));
    assert_eq!(librarian.get("/stock").unchecked().await.status(), 200);

    // Twice an hour; the third time, the 429 page. Another reader counts
    // apart.
    let contact = async |client: &Client| client.post("/contact").unchecked().await.status();
    assert_eq!(contact(&member).await, 200);
    assert_eq!(contact(&member).await, 200);
    assert_eq!(contact(&member).await, 429);
    assert_eq!(contact(&librarian).await, 200);
}

#[test]
fn routes_and_checks_say_the_rules() {
    let app = zeste::Application::new("Library", "1").with(site());
    let routes = zeste::cli::routes(&app);
    assert!(routes.contains("the page `stock`, staff"), "{routes}");
    assert!(routes.contains("the page `loans`, signed in"), "{routes}");

    let wrong = Pages::new()
        .page(
            Page::post("contact")
                .every_path("contact")
                .throttle("2/fortnight")
                .to(text),
        )
        .sign_in("login");
    let app = zeste::Application::new("Library", "1").with(wrong);
    let problems = app.plugin_problems().join("\n");
    assert!(
        problems.contains("the site's sign-in page `login` is not a page"),
        "{problems}"
    );
    assert!(
        problems.contains("the page `contact` is throttled at a rate that does not read"),
        "{problems}"
    );
}
