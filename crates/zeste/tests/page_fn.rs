//! Typed function pages (`#[zeste::pages::page]`): a page's segments are
//! its function's arguments, checked when the code compiles; read as
//! their types (a value that does not parse is the 404 page); a path per
//! language. The book's "Pages as functions" quotes it.
#![cfg(all(
    feature = "testing",
    feature = "pages",
    feature = "cli",
    feature = "i18n"
))]

use zeste::i18n::Language as _;
use zeste::pages::{Html, PageCall, PageError, Pages, page};
use zeste::testing::Client;

#[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
pub enum Lang {
    Fr,
    En,
    Es,
}

// ANCHOR: pages
/// A bread's page: its slug, then its batch, a number.
#[page(
    GET,
    path(
        Fr = "pain/{slug}/{batch}",
        En = "bread/{slug}/{batch}",
        Es = "pan/{slug}/{batch}"
    )
)]
async fn bread(page: PageCall<Lang>, slug: String, batch: u32) -> Result<Html, PageError> {
    Html::of(format!("{} {slug} #{batch}", page.lang().code()))
}

/// The order form, posted to; named apart from its function.
#[page(POST, "commander", name = "order_sent")]
async fn order(page: PageCall<Lang>) -> Result<Html, PageError> {
    Html::of(format!("ordered at {}", page.url("order_sent", &[])))
}

fn site() -> Pages<Lang> {
    Pages::new().page(bread()).page(order())
}
// ANCHOR_END: pages

#[tokio::test]
async fn a_typed_pages_segments_are_its_arguments() {
    let app = zeste::Application::new("Bakery", "1").with(site());
    let Some(db) = zeste::testing::fresh_schema(&app, "page_fn").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let answer = |path: &'static str| {
        let client = client.clone();
        async move {
            let a = client.get(path).unchecked().await;
            (a.status(), a.text())
        }
    };
    assert_eq!(
        answer("/pain/seigle/12").await,
        (200, "fr seigle #12".to_owned())
    );
    assert_eq!(
        answer("/en/bread/rye/3").await,
        (200, "en rye #3".to_owned())
    );
    // A batch that is no number: the 404 page.
    assert_eq!(answer("/pain/seigle/douze").await.0, 404);
    let posted = client.post("/es/commander").unchecked().await;
    assert_eq!(posted.text(), "ordered at /es/commander");
    assert!(app.plugin_problems().is_empty());
}
