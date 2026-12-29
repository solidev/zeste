//! A site of one language (`Pages` without a language type) in an
//! application of several (`Application::languages`, French its master):
//! zeste's own sentences on its pages are in the request's language, as on
//! the API: French by default, English for `Accept-Language: en`. A
//! page's language (`HasLanguage`, what `tr!` and zeste's messages read),
//! the JSON 404 under `json_under` (DRF's "Not found."), and an error
//! answered before the page's call (a token refused), no longer English
//! alone.
#![cfg(all(feature = "testing", feature = "pages", feature = "i18n"))]

use zeste::Application;
use zeste::pages::{Html, Page, PageCall, PageError, Pages};
use zeste::testing::Client;

#[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
pub enum Lang {
    Fr,
    En,
    Es,
}

/// The language the page is said in: its code.
async fn spoken(page: PageCall) -> Result<Html, PageError> {
    use zeste::query::translate::HasLanguage;
    Html::of(page.language_code())
}

async fn missing(_page: PageCall) -> Result<Html, PageError> {
    Err(PageError::NotFound)
}

fn app() -> Application {
    let site = Pages::new()
        .page(Page::get("spoken").every_path("langue").to(spoken))
        .page(Page::get("missing").every_path("api/missing").to(missing))
        .json_under("/api");
    Application::new("One", "1")
        .languages::<Lang>()
        .auth(Refused)
        .with(site)
}

#[tokio::test]
async fn a_page_is_in_the_request_s_language() {
    let app = app();
    let Some(db) = zeste::testing::fresh_schema(&app, "pages_one_spoken").await else {
        return;
    };
    let client = Client::new(&app, &db);
    assert_eq!(client.get("/langue").unchecked().await.text(), "fr");
    let english = client
        .get("/langue")
        .header("accept-language", "en, fr;q=0.5");
    assert_eq!(english.unchecked().await.text(), "en");
}

#[tokio::test]
async fn zeste_s_sentences_in_the_request_s_language() {
    let app = app();
    let Some(db) = zeste::testing::fresh_schema(&app, "pages_one_language").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let french = client.get("/api/missing").unchecked().await;
    assert_eq!(french.status(), 404);
    assert_eq!(french.json()["detail"], "Pas trouvé.");
    let english = client
        .get("/api/missing")
        .header("accept-language", "en")
        .unchecked()
        .await;
    assert_eq!(english.json()["detail"], "Not found.");
}

/// An error answered before the page's call (a token refused): in the
/// request's language too.
#[tokio::test]
async fn an_early_error_in_the_request_s_language() {
    let app = app();
    let Some(db) = zeste::testing::fresh_schema(&app, "pages_one_early").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let refused = client
        .get("/api/missing")
        .header("authorization", "Bearer not-a-token")
        .unchecked()
        .await;
    assert_eq!(refused.status(), 401);
    let english = Client::new(&app, &db)
        .get("/api/missing")
        .header("authorization", "Bearer not-a-token")
        .header("accept-language", "en")
        .unchecked()
        .await;
    assert_ne!(refused.json()["detail"], english.json()["detail"]);
    assert_eq!(refused.json()["detail"], FRENCH_401);
}

/// zeste's 401 in French.
const FRENCH_401: &str = "Informations d'authentification non fournies ou incorrectes.";

/// Every token is refused.
struct Refused;

impl zeste::api::Authenticate for Refused {
    fn authenticate<'a>(
        &'a self,
        _: &'a zeste::db::Db,
        authorization: Option<&'a str>,
    ) -> zeste::api::BoxFuture<'a, Result<Option<zeste::api::Identity>, zeste::api::ApiError>> {
        Box::pin(async move {
            match authorization {
                None => Ok(None),
                Some(_) => Err(zeste::api::ApiError::Unauthorized),
            }
        })
    }
}
