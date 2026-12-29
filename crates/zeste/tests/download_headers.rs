//! A file answered by an action, with its cache and its headers: the
//! application's default (`Application::download_cache`), a download's
//! own `.cache(..)` winning; `.header(..)` added, zeste's own headers
//! (here `content-type`, `etag`) not replaced; a refusal left as it is.
#![cfg(feature = "testing")]

use std::time::Duration;

use zeste::api::{Api, ApiError, Cache, Download};
use zeste::testing::Client;
use zeste::{Application, View, actions};

#[derive(View)]
#[view(path = "files")]
#[rule(anyone)]
pub struct Files;

#[actions]
impl Files {
    /// The application's default cache.
    #[action(GET, file = "text/plain")]
    pub async fn plain() -> Result<Download, ApiError> {
        Ok(Download::bytes("text/plain", b"plain".to_vec()))
    }

    /// Its own cache and headers, two of them zeste's.
    #[action(GET, file = "text/plain")]
    pub async fn own() -> Result<Download, ApiError> {
        let day = Duration::from_secs(86_400);
        Ok(Download::bytes("text/plain", b"own".to_vec())
            .cache(Cache::public(day).immutable())
            .header("X-Robots-Tag", "noindex")
            .header("content-type", "image/png")
            .header("etag", "\"mine\""))
    }

    /// Refused: no header of the download's.
    #[action(GET, file = "text/plain")]
    pub async fn refused() -> Result<Download, ApiError> {
        Err(ApiError::NotFound)
    }
}

fn app() -> Application {
    Application::new("Files", "1")
        .api(Api::new("files").view::<Files>())
        .download_cache(Cache::private(Duration::from_secs(60)))
}

#[tokio::test]
async fn a_download_s_cache_and_headers() {
    let app = app();
    let Some(db) = zeste::testing::fresh_schema(&app, "download_headers").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let plain = client.get("/files/plain").await;
    assert_eq!(plain.header("cache-control"), Some("private, max-age=60"));
    let own = client.get("/files/own").await;
    assert_eq!(
        own.header("cache-control"),
        Some("public, max-age=86400, immutable")
    );
    assert_eq!(own.header("x-robots-tag"), Some("noindex"));
    assert_eq!(own.header("content-type"), Some("text/plain"));
    assert_eq!(own.header("etag"), None);
    let refused = client.get("/files/refused").unchecked().await;
    assert_eq!(refused.status(), 404);
    assert_eq!(refused.header("cache-control"), None);
}
