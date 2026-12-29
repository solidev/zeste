//! A front end served at the site's root (`Assets::folder("/", ..)`, an
//! Angular or Vite build with its `index.html`): the route is `/{*rest}`,
//! not `//{*rest}`; `/` answers the index; the index, asked by its name,
//! is never kept (`no-cache`: it names the build's files), the other
//! files a year; a route mounted after it is not hidden by it. Through the
//! test client, axum and actix-web (which matches routes in their order).
//! On PostgreSQL (the application's state wants a database).
#![cfg(all(
    feature = "testing",
    feature = "pages",
    feature = "axum",
    feature = "actix"
))]

use std::path::PathBuf;

use zeste::Application;
use zeste::pages::Assets;
use zeste::testing::Client;

/// A build's folder: `index.html` and `assets/app-3f2a.js`, under the
/// target's scratch folder.
fn build(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(folder.join("assets")).unwrap();
    std::fs::write(folder.join("assets/app-3f2a.js"), "console.log(1)").unwrap();
    std::fs::write(folder.join("index.html"), "<div id=app></div>").unwrap();
    folder
}

fn app(folder: &PathBuf) -> Application {
    Application::new("Front", "1").with(Assets::folder("/", folder).spa("index.html"))
}

#[test]
fn the_route_at_the_root_has_one_slash() {
    let app = app(&build("assets-root-routes"));
    let paths: Vec<String> = app.route_table().into_iter().map(|r| r.1).collect();
    assert!(paths.iter().any(|p| p == "/{*rest}"), "{paths:?}");
    assert!(!paths.iter().any(|p| p.starts_with("//")), "{paths:?}");
}

#[tokio::test]
async fn a_front_end_at_the_root() {
    let folder = build("assets-root-client");
    let app = app(&folder);
    let Some(db) = zeste::testing::fresh_schema(&app, "assets_root").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let js = client.get("/assets/app-3f2a.js").unchecked().await;
    assert_eq!(js.text(), "console.log(1)");
    assert_eq!(
        js.header("cache-control"),
        Some("public, max-age=31536000, immutable")
    );
    for path in ["/", "/orders/12", "/index.html"] {
        let index = client.get(path).unchecked().await;
        assert_eq!(index.status(), 200, "{path}");
        assert_eq!(index.text(), "<div id=app></div>", "{path}");
        assert_eq!(index.header("cache-control"), Some("no-cache"), "{path}");
    }
}

#[tokio::test]
async fn axum_serves_a_front_end_at_the_root() {
    use axum::body::Body;
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let app = app(&build("assets-root-axum"));
    let Some(db) = zeste::testing::fresh_schema(&app, "assets_root_axum").await else {
        return;
    };
    let router = app.router(app.state(db));
    for (path, body) in [
        ("/", "<div id=app></div>"),
        ("/orders/12", "<div id=app></div>"),
        ("/assets/app-3f2a.js", "console.log(1)"),
    ] {
        let request = axum::http::Request::builder()
            .uri(path)
            .body(Body::empty())
            .unwrap();
        let res = router.clone().oneshot(request).await.unwrap();
        assert_eq!(res.status(), 200, "{path}");
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(String::from_utf8_lossy(&bytes), body, "{path}");
    }
}

#[tokio::test]
async fn actix_serves_the_routes_mounted_after_the_root() {
    use actix_web::{App, test, web};
    let folder = build("assets-root-actix");
    let app = app(&folder).with(Assets::folder("/static", folder.join("assets")));
    let Some(db) = zeste::testing::fresh_schema(&app, "assets_root_actix").await else {
        return;
    };
    let state = app.state(db);
    let service = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(|cfg| app.configure(cfg)),
    )
    .await;
    for (path, body) in [
        ("/static/app-3f2a.js", "console.log(1)"),
        ("/", "<div id=app></div>"),
        ("/orders/12", "<div id=app></div>"),
    ] {
        let request = test::TestRequest::get().uri(path).to_request();
        let res = test::call_service(&service, request).await;
        assert_eq!(res.status().as_u16(), 200, "{path}");
        let bytes = test::read_body(res).await;
        assert_eq!(String::from_utf8_lossy(&bytes), body, "{path}");
    }
}
