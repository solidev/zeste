//! What is answered before a request has a context, from the request
//! alone (`?lang=`, `Accept-Language`): a body too large (413) and a
//! refused origin (CSRF's 403), in French. A process of its own: the
//! body's limit is read once (`ZESTE_BODY_LIMIT`).
#![cfg(all(feature = "testing", feature = "i18n"))]

use serde_json::Value;
use zeste::api::langs::RequestLanguages;
use zeste::api::{Api, Request, Services};
use zeste::prelude::*;
use zeste::testing::Client;
use zeste::{Application, Resource};

#[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
pub enum Lang {
    Fr,
    En,
    Es,
}

#[derive(Debug, Clone, Model)]
#[model(table = "msgearly_station")]
pub struct Station {
    pub id: i64,
    pub name: String,
}

#[zeste::serializer(model = Station, fields = all)]
pub struct StationOut;

/// Stations anyone reads.
#[derive(Resource)]
#[resource(model = Station, path = "stations", out = StationOut)]
#[rule(anyone)]
pub struct Stations;

#[tokio::test]
async fn a_body_too_large_in_french() {
    // SAFETY: the only test of this process reading the setting, before
    // anything does.
    unsafe { std::env::set_var("ZESTE_BODY_LIMIT", "64") };
    let app = Application::new("Stations", "1")
        .api(Api::new("net").resource::<Stations>())
        .languages::<Lang>();
    let Some(db) = zeste::testing::fresh_schema(&app, "messages_early").await else {
        return;
    };
    let client = Client::new(&app, &db).header("accept-language", "fr");
    let big = "x".repeat(200);
    let refused = client
        .post("/stations")
        .body("application/json", big)
        .unchecked()
        .await;
    assert_eq!(refused.status(), 413);
    let body: Value = refused.json();
    assert_eq!(body["detail"], "Corps de la requête trop volumineux.");
}

#[test]
fn a_refused_origin_in_french() {
    let mut services = Services::default();
    services.insert(RequestLanguages {
        codes: <Lang as zeste::i18n::Language>::CODES,
        user: None,
    });
    let request = Request {
        method: "POST".to_owned(),
        path: "/stations".to_owned(),
        query: String::new(),
        headers: vec![
            ("origin".to_owned(), "https://evil.example".to_owned()),
            ("host".to_owned(), "library.example".to_owned()),
            ("accept-language".to_owned(), "fr".to_owned()),
        ],
        ..Request::default()
    };
    let refused = zeste::api::session::check_origin(&services, &request, true).unwrap_err();
    assert_eq!(
        refused.body()["detail"],
        "CSRF : cette requête vient de https://evil.example, pas de ce site."
    );
}
