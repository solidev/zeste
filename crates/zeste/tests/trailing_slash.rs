//! Trailing slashes (`TrailingSlash`): `/stations` or `/stations/`, the
//! application's setting and a domain's over it. Each form on zeste's own
//! dispatcher (the test client), axum and actix-web: a resource's list and
//! objects, its actions (an object's, the list's, one with a segment), a
//! view, an endpoint, the plugins' routes (`/docs` and `/status` follow
//! the setting; `/openapi.json`, `/metrics`, `/ready` do not); the other
//! form a 404. The OpenAPI document's paths, `zeste routes`, `zeste check`,
//! the test client's typed calls, the cache. On PostgreSQL.
#![cfg(all(
    feature = "testing",
    feature = "axum",
    feature = "actix",
    feature = "docs",
    feature = "health",
    feature = "metrics",
    feature = "cache"
))]

use axum::body::Body;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use zeste::api::{Api, ApiError, AppState, Ctx, TrailingSlash};
use zeste::prelude::*;
use zeste::testing::Client;
use zeste::{Application, Input, Resource, Serializer, View, actions, endpoint};

#[derive(Debug, Clone, Model)]
#[model(table = "slash_station")]
pub struct Station {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Station)]
pub struct StationOut {
    pub id: Option<i64>,
    pub name: Option<String>,
}

#[derive(Debug, Input)]
#[input(model = Station)]
pub struct StationIn {
    pub id: Option<i64>,
    pub name: Option<String>,
}

/// The stations.
#[derive(Resource)]
#[resource(model = Station, path = "stations", out = StationOut, input = StationIn, actions)]
#[rule(anyone)]
pub struct StationResource;

#[actions]
impl StationResource {
    /// A station's name, upper case: an object's action.
    #[action(GET)]
    pub async fn shout(_ctx: &Ctx, station: Station) -> Result<String, ApiError> {
        Ok(station.name.to_uppercase())
    }

    /// How many stations: the list's action.
    #[action(GET)]
    pub async fn count(ctx: &Ctx) -> Result<i64, ApiError> {
        Ok(ctx.db.count(&Query::<Station>::new()).await?)
    }

    /// A station's key by its name: a segment.
    #[action(GET, path = "by_name/{name}")]
    pub async fn by_name(ctx: &Ctx, #[path] name: String) -> Result<i64, ApiError> {
        let found = ctx
            .db
            .first(&Query::<Station>::new().filter(Station::name().eq(name)))
            .await?;
        Ok(found.ok_or(ApiError::NotFound)?.id)
    }
}

/// The same stations, in a domain that keeps its own trailing slash.
#[derive(Resource)]
#[resource(model = Station, path = "legacy/stations", out = StationOut)]
#[rule(anyone)]
pub struct LegacyStations;

/// The departures board.
#[derive(View)]
#[view(path = "board")]
#[rule(anyone)]
pub struct Board;

#[actions]
impl Board {
    /// How many stations, kept by the cache.
    #[action(GET, path = "", cached(Station))]
    pub async fn summary(ctx: &Ctx) -> Result<i64, ApiError> {
        Ok(ctx.db.count(&Query::<Station>::new()).await?)
    }

    /// A station's name: a segment on a view.
    #[action(GET, path = "stations/{station}")]
    pub async fn station(ctx: &Ctx, #[path] station: i64) -> Result<String, ApiError> {
        let found = ctx
            .db
            .first(&Query::<Station>::new().filter(Station::id().eq(station)))
            .await?;
        Ok(found.ok_or(ApiError::NotFound)?.name)
    }
}

/// Answers `pong`.
#[endpoint(POST, path = "ping", rule(anyone))]
pub async fn ping(_ctx: &Ctx) -> Result<String, ApiError> {
    Ok("pong".to_owned())
}

/// The application under `slash`; its domain `legacy` under the other.
fn app(slash: TrailingSlash) -> Application {
    let other = match slash {
        TrailingSlash::Never => TrailingSlash::Always,
        TrailingSlash::Always => TrailingSlash::Never,
    };
    Application::new("Slashes", "1")
        .trailing_slash(slash)
        .with(zeste::docs::Docs::new())
        .with(zeste::health::Health::new())
        .with(zeste::metrics::Metrics::new())
        .with(zeste::cache::Cache::memory().resource::<Board>(std::time::Duration::from_secs(60)))
        .api(
            Api::new("network")
                .resource::<StationResource>()
                .view::<Board>(),
        )
        .api(
            Api::new("legacy")
                .trailing_slash(other)
                .resource::<LegacyStations>(),
        )
        .endpoint(ping)
}

async fn database(slash: TrailingSlash, schema: &str) -> Option<(Application, Db)> {
    let app = app(slash);
    let db = zeste::testing::fresh_schema(&app, schema).await?;
    db.batch_execute(&zeste::schema::ddl(
        &[zeste::schema::Table::of::<Station>()],
    ))
    .await
    .unwrap();
    db.batch_execute("INSERT INTO slash_station (id, name) VALUES (1, 'Brest'), (2, 'Quimper')")
        .await
        .unwrap();
    Some((app, db))
}

/// Each request, and what it answers under `slash`: the paths written in
/// that form are served, the others are 404s.
fn expected(slash: TrailingSlash) -> Vec<(&'static str, String, u16)> {
    let always = slash == TrailingSlash::Always;
    // `path` in the application's form, and in the other.
    let forms = |path: &str| {
        let slashed = format!("{path}/");
        match always {
            true => (slashed, path.to_owned()),
            false => (path.to_owned(), slashed),
        }
    };
    let mut out = Vec::new();
    let mut both = |method: &'static str, path: &str, status: u16| {
        let (served, refused) = forms(path);
        out.push((method, served, status));
        out.push((method, refused, 404));
    };
    // A resource: its list, an object, its actions.
    both("GET", "/stations", 200);
    both("GET", "/stations/1", 200);
    both("GET", "/stations/1/shout", 200);
    both("GET", "/stations/count", 200);
    both("GET", "/stations/by_name/Brest", 200);
    // A view, a segment of it; an endpoint, of no domain.
    both("GET", "/board", 200);
    both("GET", "/board/stations/1", 200);
    both("POST", "/ping", 200);
    // The plugins' routes that follow the setting.
    both("GET", "/docs", 200);
    both("GET", "/docs/network", 200);
    both("GET", "/status", 200);
    // The domain under the other form.
    let (legacy, legacy_refused) = forms("/legacy/stations");
    out.push(("GET", legacy_refused, 200));
    out.push(("GET", legacy, 404));
    // The plugins' routes that do not.
    for path in [
        "/openapi.json",
        "/openapi/network.json",
        "/metrics",
        "/ready",
    ] {
        out.push(("GET", path.to_owned(), 200));
        out.push(("GET", format!("{path}/"), 404));
    }
    out
}

const BOTH: [TrailingSlash; 2] = [TrailingSlash::Never, TrailingSlash::Always];

#[tokio::test]
async fn the_dispatcher_serves_one_form() {
    for slash in BOTH {
        let schema = format!("slash_dispatch_{}", slash.name());
        let Some((app, db)) = database(slash, &schema).await else {
            return;
        };
        let client = Client::new(&app, &db);
        for (method, path, status) in expected(slash) {
            let answer = client.request(method, &path).unchecked().await;
            assert_eq!(answer.status(), status, "{slash:?}: {method} {path}");
        }
    }
}

#[tokio::test]
async fn axum_serves_one_form() {
    for slash in BOTH {
        let schema = format!("slash_axum_{}", slash.name());
        let Some((app, db)) = database(slash, &schema).await else {
            return;
        };
        let state = app.state(db.clone());
        for (method, path, status) in expected(slash) {
            let request = axum::http::Request::builder()
                .method(method)
                .uri(&path)
                .body(Body::empty())
                .unwrap();
            let res = app.router(state.clone()).oneshot(request).await.unwrap();
            let got = res.status().as_u16();
            let _ = res.into_body().collect().await;
            assert_eq!(got, status, "{slash:?}: {method} {path}");
        }
    }
}

#[actix_web::test]
async fn actix_serves_one_form() {
    use actix_web::{App, test, web};
    for slash in BOTH {
        let schema = format!("slash_actix_{}", slash.name());
        let Some((app, db)) = database(slash, &schema).await else {
            return;
        };
        let state: AppState = app.state(db.clone());
        let service = test::init_service(
            App::new()
                .app_data(web::Data::new(state))
                .configure(|cfg| app.configure(cfg)),
        )
        .await;
        for (method, path, status) in expected(slash) {
            let request = test::TestRequest::default()
                .method(method.parse().unwrap())
                .uri(&path)
                .to_request();
            let res = test::call_service(&service, request).await;
            assert_eq!(res.status().as_u16(), status, "{slash:?}: {method} {path}");
        }
    }
}

#[tokio::test]
async fn the_typed_calls_build_the_form() {
    let Some((app, db)) = database(TrailingSlash::Always, "slash_typed").await else {
        return;
    };
    // Checked against the document: its paths are in the same form.
    let client = Client::new(&app, &db);
    let page = client.list::<StationResource>().await;
    assert_eq!(page.results.len(), 2);
    let brest = client.retrieve::<StationResource>(1).await;
    assert_eq!(brest.name.as_deref(), Some("Brest"));
    let created = client
        .create::<StationResource>(&json!({ "id": 3, "name": "Morlaix" }))
        .await;
    assert_eq!(created.id, Some(3));
    let renamed = client
        .partial_update::<StationResource>(3, &json!({ "name": "Landerneau" }))
        .await;
    assert_eq!(renamed.name.as_deref(), Some("Landerneau"));
    let shout = client.action::<StationResource>("shout").on(1).send().await;
    assert_eq!((shout.status(), shout.json()), (200, json!("BREST")));
    let by_name = client
        .action::<StationResource>("by_name")
        .segment("name", "Quimper")
        .send()
        .await;
    assert_eq!(by_name.json(), json!(2));
    let station = client
        .action::<Board>("station")
        .segment("station", 1)
        .send()
        .await;
    assert_eq!(station.json(), json!("Brest"));
    let pong = client.endpoint(ping).send().await;
    assert_eq!(pong.json(), json!("pong"));
    // The domain under `Never`: its own form.
    let legacy = client.list::<LegacyStations>().await;
    assert_eq!(legacy.results.len(), 3);

    // The cache keeps the view's answer under its form (its key is the
    // view's path, not the request's).
    let first = client.get("/board/").await;
    assert_eq!(first.header("x-zeste-cache"), Some("miss"));
    let second = client.get("/board/").await;
    assert_eq!(
        (second.header("x-zeste-cache"), second.json()),
        (Some("hit"), json!(3))
    );

    // The docs' page links to the pages in the same form; the document it
    // fetches is a file's name.
    let page = client.get("/docs/network/").unchecked().await;
    let html = page.text();
    assert!(html.contains(r#""slash":"/""#), "{html}");
    assert!(
        html.contains(r#""source":"/openapi/network.json""#),
        "{html}"
    );
    let page = Client::new(&zeste_app_never(), &db)
        .get("/docs")
        .unchecked()
        .await;
    assert!(page.text().contains(r#""slash":"""#));
}

fn zeste_app_never() -> Application {
    app(TrailingSlash::Never)
}

fn paths(document: &Value) -> Vec<String> {
    document["paths"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect()
}

#[test]
fn the_document_writes_the_form() {
    let always = paths(&app(TrailingSlash::Always).openapi());
    assert_eq!(
        always,
        [
            "/stations/",
            "/stations/{id}/",
            "/stations/{id}/shout/",
            "/stations/count/",
            "/stations/by_name/{name}/",
            "/board/",
            "/board/stations/{station}/",
            "/legacy/stations",
            "/legacy/stations/{id}",
            "/ping/",
        ]
    );
    let never = paths(&app(TrailingSlash::Never).openapi());
    assert_eq!(
        never,
        [
            "/stations",
            "/stations/{id}",
            "/stations/{id}/shout",
            "/stations/count",
            "/stations/by_name/{name}",
            "/board",
            "/board/stations/{station}",
            "/legacy/stations/",
            "/legacy/stations/{id}/",
            "/ping",
        ]
    );
    // A domain's document, as the docs serve it.
    let domain = app(TrailingSlash::Always)
        .documents()
        .domain("legacy")
        .unwrap();
    assert_eq!(
        paths(&domain),
        ["/legacy/stations", "/legacy/stations/{id}"]
    );
    // The cache's parameter on the kept reads, found under their form.
    let document = app(TrailingSlash::Always).openapi();
    let board = &document["paths"]["/board/"]["get"]["parameters"];
    assert!(
        board
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["name"] == "no_cache"),
        "{board}"
    );
}

#[test]
fn zeste_routes_lists_the_form() {
    let routes = zeste::cli::routes(&app(TrailingSlash::Always));
    for line in [
        "  /stations/                               GET POST",
        "  /stations/{id}/                          GET PUT PATCH",
        "  /board/stations/{station}/               GET",
        "  /legacy/stations                         GET",
        "  /ping/                                   POST",
        "  /docs/                                   GET",
        "  /docs/…/                                 GET",
        "  /openapi/…                               GET",
        "  /status/                                 GET",
        "  /metrics                                 GET",
        "  /ready                                   GET",
        "  /openapi.json                            GET",
    ] {
        assert!(routes.contains(line), "{line}\n---\n{routes}");
    }
}

/// The stations again, at the network's path, for a domain under the
/// other form.
#[derive(Resource)]
#[resource(model = Station, path = "stations", out = StationOut)]
#[rule(anyone)]
pub struct Twin;

#[test]
fn zeste_check_finds_one_path_in_two_forms() {
    for slash in BOTH {
        let app = app(slash);
        assert!(
            app.route_problems().is_empty(),
            "{:?}",
            app.route_problems()
        );
    }
    // `/stations/` in the network, `/stations` in another domain.
    let app = app(TrailingSlash::Always).api(
        Api::new("twins")
            .trailing_slash(TrailingSlash::Never)
            .resource::<Twin>(),
    );
    assert_eq!(
        app.route_problems(),
        [
            "/stations/ (the resource `stations` (list)) and /stations (the resource `stations` \
             (list)) are one path in two forms, with and without its trailing slash: a client \
             finds one or the other; give their domains one trailing slash \
             (Api::trailing_slash)",
            "/stations/{id}/ (the resource `stations` (retrieve)) and /stations/{id} (the \
             resource `stations` (retrieve)) are one path in two forms, with and without its \
             trailing slash: a client finds one or the other; give their domains one trailing \
             slash (Api::trailing_slash)",
        ]
    );
    // In one form, it is a path served twice.
    let app = self::app(TrailingSlash::Always).api(Api::new("twins").resource::<Twin>());
    assert!(
        app.route_problems().iter().any(|p| p
            == "GET /stations/ is served twice: by the resource `stations` (list) \
                        and by the resource `stations` (list)"),
        "{:?}",
        app.route_problems()
    );
    assert!(
        zeste::testing::problems(&app)
            .iter()
            .any(|p| p.contains("is served twice")),
    );
}
