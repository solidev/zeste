//! `/` on a site whose languages all have a prefix: it sends to the home
//! of the visitor's language (the one chosen on the site, the user's, the
//! browser's, the master); and the link of a language menu, whose choice a
//! cookie keeps for `/`. The book's "Languages" quotes it.
#![cfg(all(
    feature = "testing",
    feature = "pages",
    feature = "i18n",
    feature = "cli"
))]

use std::time::Duration;

use zeste::Application;
use zeste::api::Identity;
use zeste::i18n::Language as _;
use zeste::pages::{Html, Page, PageCall, PageError, Pages};
use zeste::testing::Client;

#[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
pub enum Lang {
    Fr,
    En,
    Es,
}

async fn home(page: PageCall<Lang>) -> Result<Html, PageError> {
    Html::of(format!("home {}", page.lang().code()))
}

/// Its link to itself in English, in a language menu.
async fn talc(page: PageCall<Lang>) -> Result<Html, PageError> {
    let _: String = page.segment("slug")?;
    Html::of(page.switch_url(Lang::En))
}

/// The pages of the site: a home in French and in English, none in Spanish.
fn pages() -> Pages<Lang> {
    Pages::new()
        .page(
            Page::get("home")
                .path(Lang::Fr, "")
                .path(Lang::En, "")
                .path(Lang::Es, "inicio")
                .to(home),
        )
        .page(
            Page::get("talc")
                .every_path("i/{slug}")
                .to(talc)
                .cached(Duration::from_secs(60)),
        )
        .not_found(talc_menu)
}

/// An error page has a language menu too.
async fn talc_menu(page: PageCall<Lang>) -> Result<Html, PageError> {
    Html::of(page.switch_url(Lang::En))
}

// ANCHOR: site
fn site() -> Pages<Lang> {
    pages().prefix(Lang::Fr, "/fr")
}
// ANCHOR_END: site

fn app(pages: Pages<Lang>) -> Application {
    Application::new("Bakery", "1")
        .languages::<Lang>()
        .user_language(|user| (user.id.to_string() == "7").then(|| "en".to_owned()))
        .with(pages)
}

async fn client(pages: Pages<Lang>, schema: &str) -> Option<Client> {
    let app = app(pages);
    let db = zeste::testing::fresh_schema(&app, schema).await?;
    Some(Client::new(&app, &db))
}

#[tokio::test]
async fn the_root_sends_to_the_visitors_language() {
    let Some(client) = client(site(), "pages_root_order").await else {
        return;
    };
    let to = async |client: &Client, headers: &[(&str, &str)]| {
        let mut request = client.get("/").unchecked();
        for (name, value) in headers {
            request = request.header(name, value);
        }
        let answer = request.await;
        assert_eq!(answer.status(), 302);
        let vary = answer.header("vary");
        assert_eq!(vary, Some("Cookie, Authorization, Accept-Language"));
        assert_eq!(answer.header("cache-control"), Some("private, no-cache"));
        answer.header("location").unwrap().to_owned()
    };
    // Nothing said, or nothing known: the master.
    assert_eq!(to(&client, &[]).await, "/fr");
    assert_eq!(to(&client, &[("accept-language", "de")]).await, "/fr");
    // The browser's; a language without a home is passed over.
    let english = ("accept-language", "en-GB,en;q=0.8,fr;q=0.5");
    assert_eq!(to(&client, &[english]).await, "/en");
    let spanish = ("accept-language", "es,en;q=0.8");
    assert_eq!(to(&client, &[spanish]).await, "/en");
    // The one chosen on the site comes first, when it is one.
    let chosen = |cookie| [english, ("cookie", cookie)];
    assert_eq!(to(&client, &chosen("a=b; zeste_lang=fr")).await, "/fr");
    assert_eq!(to(&client, &chosen("zeste_lang=xx")).await, "/en");

    // The user's: before the browser's, after the one chosen.
    let user = client.as_identity(Identity {
        id: 7.into(),
        ..Default::default()
    });
    let french = ("accept-language", "fr");
    assert_eq!(to(&user, &[french]).await, "/en");
    let both = [french, ("cookie", "zeste_lang=fr")];
    assert_eq!(to(&user, &both).await, "/fr");
}

#[tokio::test]
async fn a_language_is_chosen_by_its_link() {
    let Some(client) = client(site(), "pages_root_chosen").await else {
        return;
    };
    let get = async |path: &str| client.get(path).unchecked().await;
    let link = get("/fr/i/talc").await;
    assert_eq!(link.text(), "/en/i/talc?set-lang");
    // The page kept, the choice is answered all the same.
    let chosen = get("/en/i/talc?q=a%20b&set-lang&page=2").await;
    assert_eq!(chosen.status(), 302);
    let to = chosen.header("location");
    assert_eq!(to, Some("/en/i/talc?q=a%20b&page=2"));
    assert_eq!(
        chosen.header("set-cookie"),
        Some("zeste_lang=en; Path=/; Max-Age=31536000; SameSite=Lax; HttpOnly")
    );
    let kept = chosen.header("cache-control");
    assert_eq!(kept, Some("private, no-store"));
    let page = get("/en/i/talc?q=a%20b&page=2").await;
    assert_eq!((page.status(), page.header("set-cookie")), (200, None));

    // A prefetch chooses nothing; a path no page serves neither.
    let ahead = client.get("/en/i/talc?set-lang").unchecked();
    let ahead = ahead.header("sec-purpose", "prefetch;prerender").await;
    assert_eq!((ahead.status(), ahead.header("set-cookie")), (403, None));
    let nothing = get("/en/nothing?set-lang").await;
    assert_eq!(
        (nothing.status(), nothing.header("set-cookie")),
        (404, None)
    );
    // The menu of the 404 page goes to the home.
    assert_eq!(nothing.text(), "/en?set-lang");
}

/// A language at the root: `/` is its home, and there is nothing to keep.
#[tokio::test]
async fn a_site_with_a_language_at_the_root() {
    let Some(client) = client(pages(), "pages_root_none").await else {
        return;
    };
    let answer = client.get("/").unchecked();
    let answer = answer.header("accept-language", "en").await;
    assert_eq!((answer.status(), &*answer.text()), (200, "home fr"));
    let link = client.get("/i/talc").unchecked().await;
    assert_eq!(link.text(), "/en/i/talc");
    let chosen = client.get("/en/i/talc?set-lang").unchecked().await;
    assert_eq!((chosen.status(), chosen.header("set-cookie")), (200, None));
}

#[test]
fn zeste_routes_and_check_say_it() {
    let listed = zeste::cli::routes(&app(site()));
    let line = "GET   to the home of the visitor's language";
    assert!(listed.contains(line), "{listed}");

    let homeless = Pages::new()
        .prefix(Lang::Fr, "/fr")
        .page(Page::get("talc").every_path("i/{slug}").to(talc));
    let warnings = app(homeless).plugin_warnings().join("\n");
    let warned = "nothing answers `/`: every language of the site has a prefix, and none has a \
                  home (a page of path `\"\"`) to send a visitor to";
    assert!(warnings.contains(warned), "{warnings}");
    assert_eq!(app(site()).plugin_warnings(), Vec::<String>::new());
}
