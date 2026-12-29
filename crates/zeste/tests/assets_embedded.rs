//! A front end's files built into the binary (`Assets::embedded`): each
//! file's type, an `ETag` of its hash and the `304`, a year in browsers'
//! caches, `HEAD`, an SPA's fallback, a path out of the folder refused.
//! The book's "Assets" quotes it.
#![cfg(all(feature = "testing", feature = "embedded-assets"))]

use zeste::Application;
use zeste::pages::Assets;
use zeste::testing::Client;

// ANCHOR: embed
/// The front end's build, in the binary (read from the disk in a debug
/// build): `tests/front`, from the crate's folder.
#[zeste::pages::embed("tests/front")]
struct Front;

fn app() -> Application {
    Application::new("Front", "1")
        .with(Assets::embedded::<Front>("/assets"))
        .with(Assets::embedded::<Front>("/app").spa("index.html"))
}
// ANCHOR_END: embed

#[tokio::test]
async fn assets_built_into_the_binary() {
    let app = app();
    let Some(db) = zeste::testing::fresh_schema(&app, "assets_embedded").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let js = client.get("/assets/assets/app-9c1d.js").unchecked().await;
    assert_eq!((js.status(), js.text()), (200, "console.log(2)".to_owned()));
    assert_eq!(
        js.header("content-type"),
        Some("text/javascript; charset=utf-8")
    );
    assert_eq!(
        js.header("cache-control"),
        Some("public, max-age=31536000, immutable")
    );
    let etag = js.header("etag").unwrap().to_owned();
    let again = client
        .get("/assets/assets/app-9c1d.js")
        .header("if-none-match", &etag)
        .unchecked()
        .await;
    assert_eq!((again.status(), again.text()), (304, String::new()));
    let head = client.head("/assets/assets/app-9c1d.js").unchecked().await;
    assert_eq!(
        (head.status(), head.header("content-length")),
        (200, Some("14"))
    );
    // An SPA's route: its index, `no-cache`.
    let route = client.get("/app/orders/12").unchecked().await;
    assert_eq!(route.text(), "<div id=app></div>");
    assert_eq!(route.header("cache-control"), Some("no-cache"));
    assert_eq!(
        client.get("/assets/nothing.js").unchecked().await.status(),
        404
    );
    assert_eq!(
        client
            .get("/assets/../index.html")
            .unchecked()
            .await
            .status(),
        404
    );
}
