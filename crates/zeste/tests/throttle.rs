//! Throttling (`zeste::api::throttle`): off unless rates are set; the
//! application's rates for anonymous requests (per address) and for users
//! (per user); a resource's own, an action's own, a scope two operations
//! share, `throttle(none)`; the `429`, its body and `Retry-After`; the
//! `RateLimit-*` headers when the application asks; the trusted proxies;
//! the cache, the metrics and the audit log around a refusal; the test
//! tools; the OpenAPI document; `zeste check`; two "processes" (two
//! applications) sharing their counters in Redis, and Redis down. On
//! PostgreSQL; the Redis tests when `ZESTE_TEST_REDIS_URL` names one.
#![cfg(all(
    feature = "testing",
    feature = "cache",
    feature = "metrics",
    feature = "audit"
))]

use std::sync::{Arc, Mutex};

use serde_json::Value;
use zeste::api::throttle::Throttle;
use zeste::api::{Api, ApiError, Ctx, Identity};
use zeste::prelude::*;
use zeste::testing::{Client, Test};
use zeste::{Application, Resource, Serializer, View, actions, endpoint};

#[derive(Debug, Clone, Model)]
#[model(table = "thr_station")]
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

/// The stations: the application's budget, but for their actions.
#[derive(Resource)]
#[resource(model = Station, path = "stations", out = StationOut, actions)]
#[rule(anyone)]
pub struct Stations;

#[actions]
impl Stations {
    /// How many stations: a budget of its own.
    #[action(GET, throttle(anonymous = "2/hour", user = "2/hour"))]
    pub async fn count(ctx: &Ctx) -> Result<i64, ApiError> {
        Ok(ctx.db.count(&Query::<Station>::new()).await?)
    }

    /// A report: the scope `reports`, which the board shares.
    #[action(GET, throttle(scope = "reports"))]
    pub async fn report(_ctx: &Ctx) -> Result<String, ApiError> {
        Ok("report".to_owned())
    }

    /// Counted in its resource's budget: the application's.
    #[action(GET)]
    pub async fn names(ctx: &Ctx) -> Result<Vec<String>, ApiError> {
        let all = ctx.db.all(&Query::<Station>::new()).await?;
        Ok(all.into_iter().map(|s| s.name).collect())
    }
}

/// The same rows, with rates of their own.
#[derive(Resource)]
#[resource(
    model = Station,
    path = "lines",
    out = StationOut,
    throttle(anonymous = "4/hour", user = "6/hour")
)]
#[rule(anyone)]
pub struct Lines;

/// A board, in the scope `reports`.
#[derive(View)]
#[view(path = "board")]
#[rule(anyone)]
pub struct Board;

#[actions]
impl Board {
    /// A summary, in the scope `reports`.
    #[action(GET, path = "", throttle(scope = "reports"))]
    pub async fn summary(_ctx: &Ctx) -> Result<String, ApiError> {
        Ok("summary".to_owned())
    }
}

/// Answers `pong`, never throttled.
#[endpoint(POST, path = "ping", rule(anyone), throttle(none))]
pub async fn ping(_ctx: &Ctx) -> Result<String, ApiError> {
    Ok("pong".to_owned())
}

fn bare() -> Application {
    Application::new("Throttled", "1")
        .api(
            Api::new("network")
                .resource::<Stations>()
                .resource::<Lines>()
                .view::<Board>(),
        )
        .endpoint(ping)
}

/// 3 anonymous requests an hour, 5 a user, 3 a report.
fn rates() -> Throttle {
    Throttle::anonymous("3/hour")
        .user("5/hour")
        .scope("reports", "3/hour")
}

fn app() -> Application {
    bare().throttle(rates())
}

async fn database(app: &Application, schema: &str) -> Option<Db> {
    let db = zeste::testing::fresh_schema(app, schema).await?;
    db.batch_execute(&zeste::schema::ddl(
        &[zeste::schema::Table::of::<Station>()],
    ))
    .await
    .unwrap();
    db.batch_execute("INSERT INTO thr_station (id, name) VALUES (1, 'Brest'), (2, 'Quimper')")
        .await
        .unwrap();
    Some(db)
}

fn peer(n: u8) -> std::net::SocketAddr {
    format!("203.0.113.{n}:4000").parse().unwrap()
}

fn user(id: i64) -> Identity {
    Identity {
        id: id.into(),
        is_superuser: true,
        is_staff: true,
        groups: Vec::new(),
        group_ids: Default::default(),
        data: None,
        scope: None,
    }
}

/// The statuses of `n` GETs of `path` from the address `from`.
async fn statuses(client: &Client, path: &str, from: u8, n: usize) -> Vec<u16> {
    let mut out = Vec::new();
    for _ in 0..n {
        out.push(client.get(path).peer(peer(from)).await.status());
    }
    out
}

#[tokio::test]
async fn nothing_is_throttled_unless_rates_are_set() {
    let app = bare();
    let Some(db) = database(&app, "thr_off").await else {
        return;
    };
    let client = Client::new(&app, &db);
    assert_eq!(statuses(&client, "/stations", 1, 20).await, vec![200; 20]);
    // Nor documented.
    let document = app.openapi();
    assert!(
        document["paths"]["/stations"]["get"]["responses"]
            .get("429")
            .is_none()
    );
}

#[tokio::test]
async fn the_application_rates_count_each_address_and_each_user() {
    let app = app();
    let Some(db) = database(&app, "thr_app").await else {
        return;
    };
    let client = Client::new(&app, &db);
    // Anonymous: 3 an hour per address, the list and an object together
    // (one budget for the application), an action without its own too.
    assert_eq!(statuses(&client, "/stations", 1, 2).await, [200, 200]);
    assert_eq!(statuses(&client, "/stations/1", 1, 1).await, [200]);
    let refused = client.get("/stations/names").peer(peer(1)).await;
    assert_eq!(refused.status(), 429);
    // DRF's body, and when to come back.
    let wait: u64 = refused.header("retry-after").unwrap().parse().unwrap();
    // At most two windows: the next one, once enough of this one has slid
    // out of it.
    assert!((1..=7200).contains(&wait), "{wait}");
    assert_eq!(
        refused.json(),
        serde_json::json!({
            "detail": format!("Request was throttled. Expected available in {wait} seconds.")
        })
    );
    // Another address has its own budget.
    assert_eq!(statuses(&client, "/stations", 2, 3).await, [200, 200, 200]);
    // A user: 5 an hour, superusers and staff included, wherever they
    // come from; each user apart.
    let alice = client.as_identity(user(1));
    for from in 1..=5 {
        assert_eq!(alice.get("/stations").peer(peer(from)).await.status(), 200);
    }
    assert_eq!(alice.get("/stations").await.status(), 429);
    assert_eq!(
        client.as_identity(user(2)).get("/stations").await.status(),
        200
    );
}

#[tokio::test]
async fn own_rates_scopes_and_none() {
    let app = app();
    let Some(db) = database(&app, "thr_own").await else {
        return;
    };
    let client = Client::new(&app, &db);
    // A resource's own rates replace the application's: 4 an hour.
    assert_eq!(
        statuses(&client, "/lines", 1, 5).await,
        [200, 200, 200, 200, 429]
    );
    // An action's own: 2, its resource's budget untouched.
    assert_eq!(
        statuses(&client, "/stations/count", 1, 3).await,
        [200, 200, 429]
    );
    assert_eq!(statuses(&client, "/stations", 1, 1).await, [200]);
    // A scope: the report and the board share 3 (the application's rate
    // of the scope).
    assert_eq!(
        statuses(&client, "/stations/report", 1, 2).await,
        [200, 200]
    );
    assert_eq!(statuses(&client, "/board", 1, 2).await, [200, 429]);
    assert_eq!(statuses(&client, "/stations/report", 1, 1).await, [429]);
    // `throttle(none)`: never, the application's budget spent or not.
    assert_eq!(statuses(&client, "/stations", 1, 3).await, [200, 200, 429]);
    for _ in 0..10 {
        let pong = client.post("/ping").peer(peer(1)).await;
        assert_eq!(pong.status(), 200);
    }
}

#[tokio::test]
async fn rate_limit_headers_when_the_application_asks() {
    let app = bare().throttle(rates().rate_limit_headers());
    let Some(db) = database(&app, "thr_headers").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let mut remaining = Vec::new();
    for _ in 0..4 {
        let answer = client.get("/stations").peer(peer(1)).await;
        assert_eq!(answer.header("ratelimit-limit"), Some("3"));
        let reset: u64 = answer.header("ratelimit-reset").unwrap().parse().unwrap();
        assert!((1..=3600).contains(&reset));
        remaining.push(answer.header("ratelimit-remaining").unwrap().to_owned());
    }
    // The weighted count is a little less than the requests near the
    // start of a window: at most what was sent, at least one less.
    let left: Vec<u64> = remaining.iter().map(|r| r.parse().unwrap()).collect();
    assert!(left[0] >= 2 && left[2] == 0 && left[3] == 0, "{left:?}");
    // Not throttled: none.
    let pong = client.post("/ping").peer(peer(1)).await;
    assert_eq!(pong.header("ratelimit-limit"), None);
    // Off by default.
    let app = self::app();
    let client = Client::new(&app, &db);
    let answer = client.get("/stations").peer(peer(1)).await;
    assert_eq!(answer.header("ratelimit-limit"), None);
}

#[tokio::test]
async fn behind_a_trusted_proxy_the_forwarded_address_counts() {
    // A network: every proxy of it is trusted.
    let proxies: zeste::api::Proxy = "10.0.0.0/24".parse().unwrap();
    let app = app().trusted_proxies([proxies]);
    let Some(db) = database(&app, "thr_proxy").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let from = |client: &Client, address: &str| {
        client
            .get("/stations")
            .peer("10.0.0.1:4000".parse().unwrap())
            .header("x-forwarded-for", address)
    };
    for _ in 0..3 {
        assert_eq!(from(&client, "198.51.100.1").await.status(), 200);
    }
    assert_eq!(from(&client, "198.51.100.1").await.status(), 429);
    // Another client behind the same proxy.
    assert_eq!(from(&client, "198.51.100.2").await.status(), 200);
    // Without the setting, the proxy is the client: one budget for all.
    let app = self::app();
    let client = Client::new(&app, &db);
    for _ in 0..3 {
        assert_eq!(from(&client, "198.51.100.1").await.status(), 200);
    }
    assert_eq!(from(&client, "198.51.100.3").await.status(), 429);
}

/// The audit log's entries, kept.
#[derive(Clone, Default)]
struct Kept(Arc<Mutex<Vec<(String, u16)>>>);

impl zeste::audit::Sink for Kept {
    fn write<'a>(
        &'a self,
        _: &'a Db,
        entries: &'a [zeste::audit::Entry],
    ) -> zeste::api::BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let mut kept = self.0.lock().unwrap();
            kept.extend(entries.iter().map(|e| (e.operation.to_owned(), e.status)));
            Ok(())
        })
    }
}

#[tokio::test]
async fn the_cache_does_not_answer_a_refusal_the_metrics_and_the_audit_see_it() {
    let kept = Kept::default();
    let app = app()
        .with(zeste::metrics::Metrics::new())
        .with(zeste::audit::Audit::new().sink(kept.clone()))
        .with(
            zeste::cache::Cache::memory().resource::<Stations>(std::time::Duration::from_secs(60)),
        );
    let Some(db) = database(&app, "thr_hooks").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let answers: Vec<(u16, Option<String>)> = {
        let mut out = Vec::new();
        for _ in 0..4 {
            let answer = client.get("/stations").peer(peer(1)).await;
            out.push((
                answer.status(),
                answer.header("x-zeste-cache").map(str::to_owned),
            ));
        }
        out
    };
    // Kept, then sent again, then refused: the cache does not answer it.
    assert_eq!(answers[0], (200, Some("miss".to_owned())));
    assert_eq!(answers[1], (200, Some("hit".to_owned())));
    assert_eq!(answers[3].0, 429);
    let metrics = client.get("/metrics").await.text();
    assert!(
        metrics
            .lines()
            .any(|line| line.starts_with("zeste_requests_total")
                && line.contains("status=\"429\"")
                && line.contains("operation=\"list\"")),
        "{metrics}"
    );
    // The audit log writes in batches, every second.
    let mut logged = false;
    for _ in 0..40 {
        if kept
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|(operation, status)| operation == "list" && *status == 429)
        {
            logged = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(logged, "{:?}", kept.0.lock().unwrap());
}

#[tokio::test]
async fn off_in_a_test_unless_it_asks() {
    let app = app();
    let Some(db) = database(&app, "thr_test").await else {
        return;
    };
    let t = Test::new(app, db);
    let client = t.client();
    assert_eq!(statuses(&client, "/stations", 1, 6).await, vec![200; 6]);
    t.throttle(true);
    assert_eq!(
        statuses(&client, "/stations", 1, 4).await,
        [200, 200, 200, 429]
    );
    t.throttle(false);
    assert_eq!(statuses(&client, "/stations", 1, 1).await, [200]);
}

#[test]
fn the_document_says_429_where_requests_are_throttled() {
    let document = app().openapi();
    let responses = |path: &str, method: &str| document["paths"][path][method]["responses"].clone();
    for (path, method) in [
        ("/stations", "get"),
        ("/stations/{id}", "get"),
        ("/stations/count", "get"),
        ("/stations/report", "get"),
        ("/lines", "get"),
        ("/board", "get"),
    ] {
        let refused = &responses(path, method)["429"];
        assert!(
            refused["headers"]["Retry-After"].is_object(),
            "{method} {path}: {refused}"
        );
    }
    assert_eq!(responses("/ping", "post").get("429"), None::<&Value>);
}

/// Mistakes `zeste check` reports.
mod mistaken {
    use super::*;

    /// A scope named once, a rate on an action no rule allows, an
    /// anonymous rate where only users are let in.
    #[derive(Resource)]
    #[resource(
        model = Station,
        path = "private",
        out = StationOut,
        actions,
        throttle(anonymous = "1/hour", user = "10/hour")
    )]
    #[rule(authenticated, actions(list, retrieve, lonely))]
    pub struct Private;

    #[actions]
    impl Private {
        /// In a scope of its own name: a typo?
        #[action(GET, throttle(scope = "lonly", user = "1/hour"))]
        pub async fn lonely(_ctx: &Ctx) -> Result<i64, ApiError> {
            Ok(1)
        }

        /// No rule names it.
        #[action(GET, throttle(user = "1/minute"))]
        pub async fn nobody(_ctx: &Ctx) -> Result<i64, ApiError> {
            Ok(1)
        }
    }
}

#[test]
fn zeste_check_says_what_counts_nothing() {
    let app = Application::new("Mistaken", "1")
        .api(Api::new("x").resource::<mistaken::Private>())
        .throttle(Throttle::anonymous("not a rate"));
    let problems = app.throttle_problems();
    let said = |text: &str| problems.iter().any(|p| p.contains(text));
    assert!(
        said("Throttle's anonymous rate: `not a rate` is not a rate"),
        "{problems:#?}"
    );
    assert!(
        said("the scope `lonly` is named here only"),
        "{problems:#?}"
    );
    assert!(
        said("/private: the action `nobody`: a rate on an operation no rule allows"),
        "{problems:#?}"
    );
    assert!(
        said("/private: an anonymous rate where no rule lets an anonymous request in"),
        "{problems:#?}"
    );
    assert!(zeste::testing::problems(&app).len() >= problems.len());
    // The well-made application has none.
    assert_eq!(self::app().throttle_problems(), Vec::<String>::new());
}

#[cfg(feature = "cache-redis")]
/// Two "processes" (two applications, two states) whose counters are the
/// cache's, in one Redis: one budget.
#[tokio::test]
async fn two_processes_share_their_counters_in_redis() {
    let Ok(url) = std::env::var("ZESTE_TEST_REDIS_URL") else {
        return;
    };
    if url.is_empty() {
        return;
    }
    let prefix = format!(
        "zeste-test-throttle-{}-{}:",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let process = || app().with(zeste::cache::Cache::redis(&url).unwrap().prefix(&prefix));
    let (one, two) = (process(), process());
    let Some(db) = database(&one, "thr_redis").await else {
        return;
    };
    let (one, two) = (Client::new(&one, &db), Client::new(&two, &db));
    assert_eq!(statuses(&one, "/stations", 1, 2).await, [200, 200]);
    assert_eq!(statuses(&two, "/stations", 1, 2).await, [200, 429]);
    assert_eq!(statuses(&one, "/stations", 1, 1).await, [429]);
    // Another address, its own budget, in both.
    assert_eq!(statuses(&two, "/stations", 2, 1).await, [200]);
}

/// Redis down: every request let through (and a warning logged).
#[cfg(feature = "cache-redis")]
#[tokio::test]
async fn a_store_that_fails_lets_requests_through() {
    let app = bare()
        .throttle(Throttle::anonymous("1/hour"))
        .with(zeste::cache::Cache::redis("redis://127.0.0.1:9").unwrap());
    let Some(db) = database(&app, "thr_down").await else {
        return;
    };
    let client = Client::new(&app, &db);
    assert_eq!(statuses(&client, "/stations", 1, 3).await, [200, 200, 200]);
}
