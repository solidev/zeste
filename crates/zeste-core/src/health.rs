//! A health check (feature `health`): `/status` for liveness, `/ready`
//! for readiness.
//!
//! ```ignore
//! # // from: examples/services/src/lib.rs#health
//! // /status and /ready, with the checks of the plugins below.
//! .with(zeste::health::Health::new())
//! ```
//!
//! - `GET /status` answers `{"status": "OK"}` as long as the process
//!   answers: what a liveness probe asks.
//! - `GET /ready` runs every check, at once, each within a timeout (2 s by
//!   default): `200` when all pass, `503` when any fails, with each one's
//!   result and time.
//!
//! The checks are each database's servers (its primary answers; each
//! replica answers, and its lag is shown), the checks the plugins declare
//! for the servers they depend on (the cache's Redis, the storage, the
//! mail transport), and the application's own:
//! [`Health::check`], or [`Application::health`](crate::Application::health).
//!
//! `/status` follows the application's trailing slash (`/status/` under
//! [`TrailingSlash::Always`](crate::api::TrailingSlash::Always)); `/ready`
//! does not, as `/metrics` does not: what reads them is not the API's
//! client.
//!
//! Neither route needs credentials, and neither is in the audit log; a
//! failure of `/ready` is logged (`zeste::health`, warning).

use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use crate::api::{Answer, AppState, Check, HealthChecks, Plugin, Route, Setup};

/// The health plugin: see the [module](self).
pub struct Health {
    status: String,
    ready: String,
    timeout: Duration,
    checks: Vec<Check>,
}

impl Default for Health {
    fn default() -> Self {
        Health::new()
    }
}

/// One check's result.
struct Outcome {
    name: String,
    result: Result<Option<String>, String>,
    took: Duration,
}

impl Health {
    /// The plugin at `/status` and `/ready`, each check given 2 s, with no
    /// check of the application's own.
    pub fn new() -> Health {
        Health {
            status: "/status".to_owned(),
            ready: "/ready".to_owned(),
            timeout: Duration::from_secs(2),
            checks: Vec::new(),
        }
    }

    /// Other paths for the two routes (`/healthz`, `/readyz`).
    pub fn paths(mut self, status: &str, ready: &str) -> Health {
        self.status = status.to_owned();
        self.ready = ready.to_owned();
        self
    }

    /// How long a check may take before it fails.
    pub fn timeout(mut self, timeout: Duration) -> Health {
        self.timeout = timeout;
        self
    }

    /// A check of the application's own: `Ok` (with what is worth showing),
    /// or `Err` with why it fails.
    pub fn check<F, Fut>(mut self, name: &str, check: F) -> Health
    where
        F: Fn(AppState) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = Result<Option<String>, String>> + Send + 'static,
    {
        self.checks.push(Check::new(name, check));
        self
    }
}

/// Each database's servers: the primary answers; a replica answers, and
/// its lag is told.
fn database_checks(state: &AppState) -> Vec<Check> {
    let mut checks = Vec::new();
    for (name, cluster) in state.databases.clusters() {
        for (i, db) in cluster.servers().enumerate() {
            let db = db.clone();
            let label = match i {
                0 => format!("database:{name}"),
                n => format!("database:{name}:replica{n}"),
            };
            checks.push(Check::new(&label, move |_| {
                let db = db.clone();
                async move {
                    if i == 0 {
                        let _: Vec<(i64,)> = db
                            .query_sql("SELECT 1::bigint", &[])
                            .await
                            .map_err(|e| e.to_string())?;
                        return Ok(None);
                    }
                    let lag: Vec<(f64,)> = db
                        .query_sql(
                            "SELECT COALESCE(EXTRACT(EPOCH FROM now() - pg_last_xact_replay_timestamp()), 0)::float8",
                            &[],
                        )
                        .await
                        .map_err(|e| e.to_string())?;
                    Ok(Some(format!("lag {:.1} s", lag.first().map_or(0.0, |l| l.0))))
                }
            }));
        }
    }
    checks
}

/// A check run within `timeout`, timed; past it, a failure that says so.
async fn run(check: Check, state: AppState, timeout: Duration) -> Outcome {
    let started = Instant::now();
    let result = match tokio::time::timeout(timeout, (check.run)(state)).await {
        Ok(result) => result,
        Err(_) => Err(format!("no answer within {} ms", timeout.as_millis())),
    };
    Outcome {
        name: check.name,
        result,
        took: started.elapsed(),
    }
}

/// Runs every check at once: each database's servers, the plugins',
/// the application's; whether all passed, and the body of `/ready`.
async fn ready(state: AppState, own: Vec<Check>, timeout: Duration) -> (bool, Value) {
    let mut checks = database_checks(&state);
    if let Some(HealthChecks(declared)) = state.services.get::<HealthChecks>() {
        checks.extend(declared.iter().cloned());
    }
    checks.extend(own);
    let outcomes = futures_util::future::join_all(
        checks
            .into_iter()
            .map(|check| run(check, state.clone(), timeout)),
    )
    .await;
    let ok = outcomes.iter().all(|o| o.result.is_ok());
    let mut results = Map::new();
    for outcome in outcomes {
        let ms = (outcome.took.as_secs_f64() * 10_000.0).round() / 10.0;
        let value = match &outcome.result {
            Ok(detail) => json!({ "ok": true, "ms": ms, "detail": detail }),
            Err(error) => {
                tracing::warn!(target: "zeste::health", check = outcome.name, %error, "not ready");
                json!({ "ok": false, "ms": ms, "error": error })
            }
        };
        results.insert(outcome.name, value);
    }
    let status = if ok { "OK" } else { "FAIL" };
    (ok, json!({ "status": status, "checks": results }))
}

impl Plugin for Health {
    fn install(self, setup: &mut Setup<'_>) {
        // `/status` follows the application's trailing slash (`/status/`);
        // `/ready`, for the orchestrator, keeps its path.
        setup.route(
            Route::get(&self.status, |_| async {
                Answer::value(200, &json!({ "status": "OK" }))
            })
            .follows_trailing_slash(),
        );
        let (own, timeout) = (self.checks, self.timeout);
        setup.route(Route::get(&self.ready, move |call| {
            let own = own.clone();
            async move {
                let (ok, body) = ready(call.state, own, timeout).await;
                let mut answer = Answer::value(if ok { 200 } else { 503 }, &body);
                answer.set_header("cache-control", "no-store");
                answer
            }
        }));
    }
}
