//! A page's address from an action of the API (`SiteUrls`, `PageLink`):
//! whole, in the language asked for, its segments escaped; the links
//! declared compared with the site by `zeste check`; a link that goes
//! nowhere an error, never `#`.
#![cfg(all(feature = "testing", feature = "pages", feature = "i18n"))]

use zeste::api::{ApiError, Ctx};
use zeste::pages::{
    Html, LinkError, OneLanguage, Page, PageCall, PageError, PageLink, Pages, SiteLanguage,
    SiteUrls,
};
use zeste::testing::Client;
use zeste::{Application, endpoint};

#[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
pub enum Lang {
    Fr,
    En,
    Es,
}

// ANCHOR: link
/// Where a password is chosen, its token in the mail.
pub const PASSWORD: PageLink<2> = PageLink::new("password", ["id", "token"]);
// ANCHOR_END: link

/// No page of the site.
pub const LOST: PageLink<0> = PageLink::new("lost", []);

// ANCHOR: action
/// The address a mail gives, to choose a new password.
#[endpoint(POST, path = "password-link", rule(anyone))]
pub async fn password_link(ctx: &Ctx) -> Result<String, ApiError> {
    let site = ctx
        .service::<SiteUrls<Lang>>()
        .ok_or_else(|| ApiError::Internal("no site".to_owned()))?;
    Ok(site.url_in(Lang::En, &PASSWORD, [&7, &"a/b"])?)
}
// ANCHOR_END: action

/// A link nobody declared, to a page that is not there.
#[endpoint(POST, path = "lost-link", rule(anyone))]
pub async fn lost_link(ctx: &Ctx) -> Result<String, ApiError> {
    let site = ctx.service::<SiteUrls<Lang>>().unwrap();
    assert_eq!(
        site.url_in(Lang::Fr, &LOST, []),
        Err(LinkError::NoPage("lost"))
    );
    Ok(site.url_in(Lang::Fr, &LOST, [])?)
}

async fn text<L: SiteLanguage>(_page: PageCall<L>) -> Result<Html, PageError> {
    Html::of("here")
}

// ANCHOR: site
fn site() -> Pages<Lang> {
    Pages::new()
        .origin("https://example.org/")
        .link(PASSWORD)
        .page(
            Page::get("password")
                .path(Lang::Fr, "mot-de-passe/{id}/{token}")
                .path(Lang::En, "password/{id}/{token}")
                .path(Lang::Es, "clave/{id}/{token}")
                .to(text),
        )
}
// ANCHOR_END: site

fn problems<L: SiteLanguage>(site: Pages<L>) -> Vec<String> {
    Application::new("Links", "1").with(site).plugin_problems()
}

#[tokio::test]
async fn an_action_writes_a_page_s_address() {
    let app = Application::new("Links", "1")
        .with(site())
        .endpoint(password_link)
        .endpoint(lost_link);
    let Some(db) = zeste::testing::fresh_schema(&app, "page_links").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let link = client.endpoint(password_link).send().await;
    assert_eq!(link.json(), "https://example.org/en/password/7/a%2Fb");
    let page = client.get("/en/password/7/a%2Fb").unchecked().await;
    assert_eq!(page.text(), "here");
    assert_eq!(client.endpoint(lost_link).send().await.status(), 500);
}

#[test]
fn the_links_are_compared_with_the_site() {
    assert_eq!(problems(site()), Vec::<String>::new());
    let wrong = site()
        .link(LOST)
        .link(PageLink::new("password", ["id"]))
        .page(Page::post("sent").every_path("envoi").to(text))
        .link(PageLink::new("sent", []));
    assert_eq!(
        problems(wrong),
        [
            "a link to the page `lost`: the site has no page of this name",
            "a link to the page `password` gives the segments `id`: the page has `id`, `token`",
            "a link to the page `sent`, which answers a POST: a link is a GET",
        ]
    );
}

#[test]
fn a_site_in_one_language_without_its_origin() {
    let home: PageLink<0> = PageLink::new("home", []);
    let one =
        || -> Pages<OneLanguage> { Pages::new().page(Page::get("home").every_path("").to(text)) };
    // Nothing is asked of a site that mails nothing.
    assert_eq!(problems(one()), Vec::<String>::new());
    assert_eq!(
        problems(one().link(home)),
        [
            "the site does not say its origin, which an address in a mail needs: \
             `Pages::origin(\"https://…\")`"
        ]
    );
    // A crate's pages, its links with them.
    let whole = Pages::new().origin("https://a.org").merge(one().link(home));
    assert_eq!(problems(whole), Vec::<String>::new());
}
