//! Routes that are not resources, beside zeste's: in a domain and in the
//! application, on both frameworks, and in the OpenAPI document when they
//! are described. No database: the routes added here do not read one.

use serde_json::json;
use zeste::Application;
#[cfg(any(feature = "axum", feature = "actix"))]
use zeste::prelude::Db;

/// The network's API with a route of its own, and the application with
/// another: what an application with a health check and a webhook writes.
#[cfg_attr(not(any(feature = "axum", feature = "actix")), allow(unused_mut))]
fn app() -> Application {
    let mut network = sample::api::network::api();
    let mut app = Application::new("Routes", "1");
    #[cfg(feature = "axum")]
    {
        use axum::routing::get;
        network =
            network.axum(|| axum::Router::new().route("/network/ping", get(|| async { "pong" })));
        app = app.axum(|| axum::Router::new().route("/health", get(|| async { "ok" })));
    }
    #[cfg(feature = "actix")]
    {
        use actix_web::web;
        network = network.actix(|cfg| {
            cfg.route("/network/ping", web::get().to(|| async { "pong" }));
        });
        app = app.actix(|cfg| {
            cfg.route("/health", web::get().to(|| async { "ok" }));
        });
    }
    let network = network.describe(|document| {
        document.path(
            "/network/ping",
            "get",
            json!({ "summary": "Answers pong", "responses": { "200": { "description": "pong" } } }),
        )
    });
    app.api(network).models(sample::network::migrations())
}

/// A database that is never reached: the pool connects on first use.
#[cfg(any(feature = "axum", feature = "actix"))]
fn db() -> Db {
    Db::connect("postgres://nobody@127.0.0.1:1/none").unwrap()
}

#[test]
fn described_routes_are_in_the_document() {
    let document = app().openapi();
    let mut paths: Vec<&String> = document["paths"].as_object().unwrap().keys().collect();
    paths.sort();
    assert_eq!(
        paths,
        [
            "/granted_lines",
            "/granted_lines/{id}",
            "/images",
            "/images/{id}",
            "/lines",
            "/lines/editable",
            "/lines/get_flags",
            "/lines/{id}",
            "/lines/{id}/add_flag",
            "/lines/{id}/add_image",
            "/lines/{id}/get_image",
            "/lines/{id}/get_logo",
            "/lines/{id}/remove_flag",
            "/lines/{id}/remove_image",
            "/lines/{id}/set_logo",
            "/lines/{id}/unset_logo",
            "/lines/{id}/update_image",
            "/lines/{id}/update_logo",
            "/network/ping",
            "/notes",
            "/notes/{id}",
            "/notes/{note}/replies",
            "/notes/{note}/replies/{id}",
            "/operators",
            "/operators/{id}",
            "/regions",
            "/regions/{id}",
            "/regions/{region}/stations",
            "/regions/{region}/stations/by_code/{code}",
            "/regions/{region}/stations/clock",
            "/regions/{region}/stations/count",
            "/regions/{region}/stations/geojson",
            "/regions/{region}/stations/similar",
            "/regions/{region}/stations/{id}",
            "/regions/{region}/stations/{id}/count",
            "/regions/{region}/stations/{station}/notes",
            "/regions/{region}/stations/{station}/notes/{id}",
            "/replies",
            "/replies/{id}",
            "/stations",
            "/stations/by_code/{code}",
            "/stations/clock",
            "/stations/count",
            "/stations/geojson",
            "/stations/similar",
            "/stations/{id}",
            "/stations/{id}/count",
            "/stations/{station}/notes",
            "/stations/{station}/notes/{id}"
        ]
    );
    assert_eq!(
        document["paths"]["/network/ping"]["get"]["summary"],
        "Answers pong"
    );
}

#[cfg(feature = "axum")]
#[tokio::test]
async fn axum_serves_the_routes_of_a_domain_and_of_the_application() {
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    let app = app();
    for (uri, expected) in [("/network/ping", "pong"), ("/health", "ok")] {
        let response = app
            .router(app.state(db()))
            .oneshot(Request::get(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), 200, "{uri}");
        let body = response.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(body, expected.as_bytes(), "{uri}");
    }
}

#[cfg(feature = "actix")]
#[actix_web::test]
async fn actix_serves_the_routes_of_a_domain_and_of_the_application() {
    use actix_web::{App, test, web};

    let app = app();
    let service = test::init_service(
        App::new()
            .app_data(web::Data::new(app.state(db())))
            .configure(|cfg| app.configure(cfg)),
    )
    .await;
    for (uri, expected) in [("/network/ping", "pong"), ("/health", "ok")] {
        let response =
            test::call_service(&service, test::TestRequest::get().uri(uri).to_request()).await;
        assert_eq!(response.status(), 200, "{uri}");
        assert_eq!(
            test::read_body(response).await,
            expected.as_bytes(),
            "{uri}"
        );
    }
}
