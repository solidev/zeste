//! CORS on the railway (`zeste::api::cors::Cors`): a front end of another
//! origin asks first (`OPTIONS`, a preflight), then reads the answers'
//! `Access-Control-*`. The same cases through axum and actix-web: a
//! preflight answered on any path (a resource, an action, a plugin's
//! route, a path not served), refused to another origin; the headers on
//! answers, errors included; nothing without the setting.
#![cfg(all(feature = "axum", feature = "actix"))]

mod common;

use zeste::testing::Test;

use zeste::api::cors::Cors;
use zeste::db::Db;

const ADMIN: &str = "https://admin.railway.example";

/// An answer: its status and headers (names in lower case).
struct Answered {
    status: u16,
    headers: Vec<(String, String)>,
}

impl Answered {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

/// A request: `OPTIONS` with the preflight's headers, or another method
/// with `Origin`.
fn headers(method: &str, origin: &str) -> Vec<(&'static str, String)> {
    let mut headers = vec![("origin", origin.to_owned())];
    if method == "OPTIONS" {
        headers.push(("access-control-request-method", "GET".to_owned()));
        headers.push((
            "access-control-request-headers",
            "authorization,content-type".to_owned(),
        ));
    }
    headers
}

async fn axum(
    app: &zeste::Application,
    db: &Db,
    method: &str,
    uri: &str,
    origin: &str,
) -> Answered {
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;
    let mut request = Request::builder().method(method).uri(uri);
    for (name, value) in headers(method, origin) {
        request = request.header(name, value);
    }
    let res = app
        .router(app.state(db.clone()))
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    Answered {
        status: res.status().as_u16(),
        headers: res
            .headers()
            .iter()
            .map(|(n, v)| (n.as_str().to_owned(), v.to_str().unwrap_or("").to_owned()))
            .collect(),
    }
}

async fn actix(
    app: &zeste::Application,
    db: &Db,
    method: &str,
    uri: &str,
    origin: &str,
) -> Answered {
    use actix_web::{App, test, web};
    let service = test::init_service(
        App::new()
            .wrap(app.actix_cors())
            .app_data(web::Data::new(app.state(db.clone())))
            .configure(|cfg| app.configure(cfg)),
    )
    .await;
    let mut request = test::TestRequest::default()
        .method(method.parse().unwrap())
        .uri(uri);
    for (name, value) in headers(method, origin) {
        request = request.insert_header((name, value));
    }
    let res = test::call_service(&service, request.to_request()).await;
    Answered {
        status: res.status().as_u16(),
        headers: res
            .headers()
            .iter()
            .map(|(n, v)| (n.as_str().to_owned(), v.to_str().unwrap_or("").to_owned()))
            .collect(),
    }
}

/// The cases, through one adapter.
macro_rules! cases {
    ($send:ident, $db:expr) => {{
        let db = $db;
        let app = sample::app().with(Cors::origins([ADMIN]).allow_headers(["x-route-url"]));

        // A preflight on a resource, an action, a plugin's route, a path
        // not served: answered, for the origin.
        for uri in ["/stations", "/stations/count", "/status", "/nowhere"] {
            let res = $send(&app, &db, "OPTIONS", uri, ADMIN).await;
            assert!(res.status < 300, "{uri}: {}", res.status);
            assert_eq!(
                res.header("access-control-allow-origin"),
                Some(ADMIN),
                "{uri}"
            );
            let allowed = res
                .header("access-control-allow-headers")
                .unwrap_or("")
                .to_lowercase();
            assert!(allowed.contains("authorization"), "{uri}: {allowed}");
            assert!(
                res.header("access-control-allow-methods")
                    .unwrap_or("")
                    .contains("PATCH")
            );
            assert_eq!(res.header("access-control-max-age"), Some("86400"));
        }
        // Another origin: not allowed.
        let res = $send(
            &app,
            &db,
            "OPTIONS",
            "/stations",
            "https://elsewhere.example",
        )
        .await;
        assert_eq!(res.header("access-control-allow-origin"), None);

        // The answers carry them, errors included, and expose zeste's own
        // headers to the client.
        for (uri, status) in [
            ("/stations", 200),
            ("/stations/999999", 404),
            ("/nowhere", 404),
        ] {
            let res = $send(&app, &db, "GET", uri, ADMIN).await;
            assert_eq!(res.status, status, "{uri}");
            assert_eq!(
                res.header("access-control-allow-origin"),
                Some(ADMIN),
                "{uri}"
            );
        }
        let res = $send(&app, &db, "GET", "/stations", ADMIN).await;
        let exposed = res
            .header("access-control-expose-headers")
            .unwrap_or("")
            .to_lowercase();
        assert!(
            exposed.contains("content-disposition") && exposed.contains("etag"),
            "{exposed}"
        );
        // A write without credentials: refused, with the headers.
        let res = $send(&app, &db, "DELETE", "/stations/1", ADMIN).await;
        assert!(matches!(res.status, 401 | 403), "{}", res.status);
        assert_eq!(res.header("access-control-allow-origin"), Some(ADMIN));

        // Every origin.
        let any = sample::app().with(Cors::any());
        let res = $send(
            &any,
            &db,
            "OPTIONS",
            "/stations",
            "https://elsewhere.example",
        )
        .await;
        assert_eq!(res.header("access-control-allow-origin"), Some("*"));

        // Without the setting: no CORS at all.
        let off = sample::app();
        let res = $send(&off, &db, "GET", "/stations", ADMIN).await;
        assert_eq!(res.header("access-control-allow-origin"), None);
        let res = $send(&off, &db, "OPTIONS", "/stations", ADMIN).await;
        assert_eq!(res.header("access-control-allow-origin"), None);
    }};
}

#[zeste::test(seed = "../seed.sql")]
async fn axum_answers_cors(t: Test) {
    let db = t.db.clone();
    cases!(axum, db);
}

#[zeste::test(seed = "../seed.sql")]
async fn actix_answers_cors(t: Test) {
    let db = t.db.clone();
    cases!(actix, db);
}

/// Credentials with every origin: browsers refuse it, so does the build.
#[test]
#[should_panic(expected = "credentials cannot go with every origin")]
fn credentials_with_every_origin_stop_the_build() {
    let _ = sample::app().with(Cors::any().credentials(true));
}

/// The environment's settings.
#[test]
fn read_from_the_environment() {
    // One test sets them: the others do not read them.
    unsafe {
        std::env::set_var("ZESTE_CORS_ORIGINS", "https://a.example, https://b.example");
        std::env::set_var("ZESTE_CORS_ALLOW_HEADERS", "x-route-url");
        std::env::set_var("ZESTE_CORS_MAX_AGE", "600");
    }
    let cors = Cors::from_env().unwrap();
    assert_eq!(
        cors.origins,
        zeste::api::cors::Origins::List(vec![
            "https://a.example".into(),
            "https://b.example".into()
        ])
    );
    assert!(cors.allow_headers.contains(&"x-route-url".to_owned()));
    assert_eq!(cors.max_age, 600);
    unsafe {
        std::env::set_var("ZESTE_CORS_ORIGINS", "*");
        std::env::set_var("ZESTE_CORS_CREDENTIALS", "true");
    }
    assert!(Cors::from_env().is_err());
    unsafe {
        for name in [
            "ZESTE_CORS_ORIGINS",
            "ZESTE_CORS_ALLOW_HEADERS",
            "ZESTE_CORS_MAX_AGE",
            "ZESTE_CORS_CREDENTIALS",
        ] {
            std::env::remove_var(name);
        }
    }
    assert!(!Cors::from_env().unwrap().is_on());
}
