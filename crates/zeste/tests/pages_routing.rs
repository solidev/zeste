//! How a request finds its page: the most specific path wins whatever
//! the order the pages were added in, a path in another form than the
//! site's is a `301` to it, pages built apart are included under a
//! prefix, `zeste routes` lists the pages, and `zeste check` says which
//! page a route of the application hides. The book's "Routing" quotes it.
#![cfg(all(feature = "testing", feature = "pages", feature = "cli"))]

use zeste::Application;
use zeste::api::TrailingSlash;
use zeste::pages::{Assets, Html, Page, PageCall, PageError, Pages};
use zeste::testing::Client;

/// A bread's page: its slug.
async fn bread(page: PageCall) -> Result<Html, PageError> {
    let slug: String = page.segment("slug")?;
    Html::of(format!("bread {slug}"))
}

/// The form of a new bread.
async fn new_bread(page: PageCall) -> Result<Html, PageError> {
    Html::of(format!("new, at {}", page.url("new_bread", &[])))
}

/// A post of the blog, and the link to itself.
async fn post(page: PageCall) -> Result<Html, PageError> {
    let slug: String = page.segment("slug")?;
    Html::of(page.url("blog:post", &[("slug", &slug)]))
}

/// The blog's pages, built apart (a crate of their own).
fn blog() -> Pages {
    Pages::new().page(Page::get("post").every_path("{slug}").to(post))
}

// ANCHOR: site
fn site() -> Pages {
    Pages::new()
        // Added first, but `pain/nouveau` wins on its own path: a fixed
        // part before a segment.
        .page(Page::get("bread").every_path("pain/{slug}").to(bread))
        .page(
            Page::get("new_bread")
                .every_path("pain/nouveau")
                .to(new_bread),
        )
        // The blog's pages at `/blog/…`, named `blog:…`.
        .include("blog", blog())
}
// ANCHOR_END: site

async fn served(app: Application, schema: &str) -> Option<(Application, zeste::db::Db)> {
    let db = zeste::testing::fresh_schema(&app, schema).await?;
    Some((app, db))
}

#[tokio::test]
async fn the_most_specific_path_wins() {
    let app = Application::new("Bakery", "1").with(site());
    let Some((app, db)) = served(app, "pages_routing_order").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let text = async |path: &str| client.get(path).unchecked().await.text();
    assert_eq!(text("/pain/nouveau").await, "new, at /pain/nouveau");
    assert_eq!(text("/pain/seigle").await, "bread seigle");
    assert_eq!(text("/blog/hello").await, "/blog/hello");
}

#[tokio::test]
async fn another_form_of_a_path_is_moved() {
    let app = Application::new("Bakery", "1").with(site());
    let Some((app, db)) = served(app, "pages_routing_slash").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let moved = async |path: &str| {
        let answer = client.get(path).unchecked().await;
        (
            answer.status(),
            answer.header("location").map(str::to_owned),
        )
    };
    let to = |path: &str| (301, Some(path.to_owned()));
    assert_eq!(moved("/pain/seigle/").await, to("/pain/seigle"));
    assert_eq!(moved("//pain//seigle?x=1").await, to("/pain/seigle?x=1"));
    // A path no page serves is not moved: the 404 page.
    assert_eq!(moved("/rien/").await, (404, None));
}

#[tokio::test]
async fn a_site_whose_paths_end_with_a_slash() {
    let pages = site().trailing_slash(TrailingSlash::Always);
    let app = Application::new("Bakery", "1").with(pages);
    let Some((app, db)) = served(app, "pages_routing_always").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let answer = client.get("/pain/nouveau").unchecked().await;
    assert_eq!(answer.status(), 301);
    assert_eq!(answer.header("location"), Some("/pain/nouveau/"));
    let answer = client.get("/pain/nouveau/").unchecked().await;
    assert_eq!(answer.text(), "new, at /pain/nouveau/");
}

#[test]
fn zeste_routes_lists_the_pages() {
    let app = Application::new("Bakery", "1").with(site());
    let routes = zeste::cli::routes(&app);
    for line in [
        "(the pages)",
        "/pain/{slug}                             GET   the page `bread`",
        "/pain/nouveau                            GET   the page `new_bread`",
        "/blog/{slug}                             GET   the page `blog:post`",
    ] {
        assert!(routes.contains(line), "{line}\n{routes}");
    }
}

#[test]
fn a_page_hidden_by_a_route_of_the_application() {
    let pages = site().page(Page::get("logo").every_path("static/logo").to(bread));
    let app = Application::new("Bakery", "1")
        .with(Assets::folder("static", "tests/templates"))
        .with(pages);
    let problems = app.plugin_problems().join("\n");
    assert!(
        problems.contains(
            "the page `logo` (`/static/logo`) is not reached where `/static/{*rest}` matches: \
             a plugin's route is served first; give the page another path"
        ),
        "{problems}"
    );
}

#[test]
fn included_pages_with_error_pages_of_their_own() {
    let blog = blog().not_found(new_bread);
    let app = Application::new("Bakery", "1").with(Pages::new().include("blog", blog));
    let problems = app.plugin_problems().join("\n");
    assert!(
        problems.contains("the pages included as `blog` have error pages of their own"),
        "{problems}"
    );
}

#[test]
fn merged_pages_with_settings_of_their_own() {
    let blog = blog().origin("https://example.org").sign_in("post");
    let app = Application::new("Bakery", "1").with(Pages::new().merge(blog));
    let problems = app.plugin_problems().join("\n");
    assert!(
        problems.contains(
            "the pages merged have settings of their own (`Pages::origin`, `Pages::sign_in`): \
             the site's are followed; give them to the site"
        ),
        "{problems}"
    );
}

#[test]
fn pages_that_hide_each_other_partly_are_warned_of() {
    // `pain/{slug}` and `{shop}/nouveau` both match `/pain/nouveau`
    // (which `new_bread` answers here); `{shop}/contact` meets
    // `pain/{slug}` at `/pain/contact`, where the bread's page wins.
    let pages = site().page(Page::get("contact").every_path("{shop}/contact").to(bread));
    let app = Application::new("Bakery", "1").with(pages);
    let warnings = app.plugin_warnings().join("\n");
    assert!(
        warnings.contains(
            "the pages `bread` (`/pain/{slug}`) and `contact` (`/{shop}/contact`) both match \
             `/pain/contact`: `bread` is answered there, never `contact`; give one a fixed part \
             the other has not, if that is not meant"
        ),
        "{warnings}"
    );
    // A page more specific everywhere is the usual case: not warned of.
    assert!(!warnings.contains("`new_bread`"), "{warnings}");
    assert!(app.plugin_problems().is_empty());
}
