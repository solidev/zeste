//! Metrics for Prometheus (zeste's feature `metrics`, the crate `zeste-metrics`, which `zeste` re-exports as `zeste::metrics`).
//!
//! ```ignore
//! # // from: examples/services/src/lib.rs#metrics
//! // For Prometheus, at /metrics.
//! .with(zeste::metrics::Metrics::new())
//! ```
//!
//! The plugin counts every resource call (a hook) and every statement (an
//! observer), and serves the series at `/metrics`, in the text format
//! Prometheus reads:
//!
//! | Series | Labels |
//! | --- | --- |
//! | `zeste_requests_total`, `zeste_request_duration_seconds` | `resource`, `operation`, `method`, `status` (the duration without `status`) |
//! | `zeste_statements_total`, `zeste_statement_duration_seconds` | `database`, `kind` (select, insert, update, delete, raw), `table`, `outcome` (ok, error; the duration without it) |
//! | `zeste_rows_total` | `database`, `kind`, `table`: rows read, or changed |
//! | `zeste_writes_committed_total` | `database`, `table`: writes kept, a transaction counted once per table |
//! | `zeste_db_connections` | `database`, `server` (0 the primary, then the replicas), `state` (open, idle, max) |
//!
//! Labels are a resource's path, never a request's: one series per route,
//! not one per object. `/metrics` is not in the OpenAPI document; put it
//! behind what keeps it private (a proxy that does not forward it), or
//! give it another path ([`Metrics::path`]).
//!
//! The application adds series of its own to the same registry
//! ([`Metrics::register`]), and finds the plugin as a service
//! (`ctx.service::<Metrics>()`).

// What the derives and helpers write, `::zeste::…`, is zeste's core: this
// crate is a plugin outside it (the book, "Plugins").
extern crate zeste_core as zeste;

use std::sync::{Arc, Mutex};
use std::time::Instant;
use zeste::db::locks::Held as _;

/// The crate the series come from, in the version zeste serves: a series
/// of one's own (`Counter`, `Histogram`, `Family`) is made with it,
/// without a dependency of the application's own.
pub use prometheus_client;

use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::encoding::text::encode;
use prometheus_client::metrics::counter::Counter;
use prometheus_client::metrics::family::Family;
use prometheus_client::metrics::gauge::Gauge;
use prometheus_client::metrics::histogram::{Histogram, exponential_buckets};
use prometheus_client::registry::{Metric, Registry};

use zeste::api::{Answer, Around, BoxFuture, Call, Next, Plugin, Route, Setup};
use zeste::db::observe::{Observe, Statement};

/// The labels of `zeste_requests_total`.
#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct RequestLabels {
    resource: String,
    operation: String,
    method: String,
    status: String,
}

/// The labels of `zeste_request_duration_seconds`: a request's, without
/// its status.
#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct RouteLabels {
    resource: String,
    operation: String,
    method: String,
}

/// The labels of `zeste_statements_total`.
#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct StatementLabels {
    database: String,
    kind: String,
    table: String,
    outcome: String,
}

/// The labels of `zeste_statement_duration_seconds` and `zeste_rows_total`.
#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct KindLabels {
    database: String,
    kind: String,
    table: String,
}

/// The labels of `zeste_writes_committed_total`.
#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct TableLabels {
    database: String,
    table: String,
}

/// The labels of `zeste_db_connections`.
#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
struct PoolLabels {
    database: String,
    server: String,
    state: String,
}

/// A histogram of durations, in seconds.
fn seconds() -> Histogram {
    // 1 ms to about 16 s.
    Histogram::new(exponential_buckets(0.001, 2.0, 15))
}

type Histograms<L> = Family<L, Histogram, fn() -> Histogram>;

/// zeste's series, registered once and shared by the plugin's clones.
struct Series {
    requests: Family<RequestLabels, Counter>,
    request_duration: Histograms<RouteLabels>,
    statements: Family<StatementLabels, Counter>,
    statement_duration: Histograms<KindLabels>,
    rows: Family<KindLabels, Counter>,
    committed: Family<TableLabels, Counter>,
    connections: Family<PoolLabels, Gauge>,
}

/// The metrics plugin: see the [module](self).
#[derive(Clone)]
pub struct Metrics {
    registry: Arc<Mutex<Registry>>,
    series: Arc<Series>,
    path: String,
}

impl Default for Metrics {
    fn default() -> Self {
        Self::new()
    }
}

impl Metrics {
    /// The plugin with zeste's series registered, served at `/metrics`.
    pub fn new() -> Metrics {
        let series = Series {
            requests: Family::default(),
            request_duration: Family::new_with_constructor(seconds),
            statements: Family::default(),
            statement_duration: Family::new_with_constructor(seconds),
            rows: Family::default(),
            committed: Family::default(),
            connections: Family::default(),
        };
        let mut registry = Registry::with_prefix("zeste");
        registry.register(
            "requests",
            "Resource calls answered",
            series.requests.clone(),
        );
        registry.register(
            "request_duration_seconds",
            "Time to answer a resource call",
            series.request_duration.clone(),
        );
        registry.register("statements", "Statements run", series.statements.clone());
        registry.register(
            "statement_duration_seconds",
            "Time a statement took",
            series.statement_duration.clone(),
        );
        registry.register(
            "rows",
            "Rows read by a select, or changed by a write",
            series.rows.clone(),
        );
        registry.register(
            "writes_committed",
            "Writes kept, per table (a transaction counts once per table)",
            series.committed.clone(),
        );
        registry.register(
            "db_connections",
            "Connections of the pools",
            series.connections.clone(),
        );
        Metrics {
            registry: Arc::new(Mutex::new(registry)),
            series: Arc::new(series),
            path: "/metrics".to_owned(),
        }
    }

    /// Serves the series at `path` rather than `/metrics`.
    pub fn path(mut self, path: &str) -> Metrics {
        self.path = path.to_owned();
        self
    }

    /// Adds a series of the application's own (its name is prefixed with
    /// `zeste_`).
    pub fn register(&self, name: &str, help: &str, metric: impl Metric) {
        self.registry.held().register(name, help, metric);
    }

    /// The series, in Prometheus's text format.
    pub fn encode(&self) -> String {
        let mut out = String::new();
        let registry = self.registry.held();
        // Writing to a String cannot fail.
        let _ = encode(&mut out, &registry);
        out
    }

    /// Reads the pools' connections into their gauges.
    fn read_pools(&self, databases: &zeste::api::Databases) {
        for (name, cluster) in databases.clusters() {
            for (index, db) in cluster.servers().enumerate() {
                let Some(status) = db.pool_status() else {
                    continue;
                };
                for (state, value) in [
                    ("open", status.size),
                    ("idle", status.available),
                    ("max", status.max_size),
                ] {
                    self.series
                        .connections
                        .get_or_create(&PoolLabels {
                            database: name.to_owned(),
                            server: index.to_string(),
                            state: state.to_owned(),
                        })
                        .set(value as i64);
                }
            }
        }
    }
}

/// The hook that times and counts each resource call.
struct Hook(Metrics);

impl Around for Hook {
    fn around<'a>(&'a self, call: &'a Call<'a>, next: Next<'a>) -> BoxFuture<'a, Answer> {
        Box::pin(async move {
            let started = Instant::now();
            let answer = next.run(call).await;
            let series = &self.0.series;
            let (resource, operation, method) = (
                call.path().to_owned(),
                call.operation.name().to_owned(),
                call.request.method.clone(),
            );
            series
                .request_duration
                .get_or_create(&RouteLabels {
                    resource: resource.clone(),
                    operation: operation.clone(),
                    method: method.clone(),
                })
                .observe(started.elapsed().as_secs_f64());
            series
                .requests
                .get_or_create(&RequestLabels {
                    resource,
                    operation,
                    method,
                    status: answer.status.to_string(),
                })
                .inc();
            answer
        })
    }
}

impl Observe for Metrics {
    fn statement(&self, statement: &Statement<'_>) {
        let (database, kind, table) = (
            statement.database.to_owned(),
            statement.kind.as_str().to_owned(),
            statement.table.unwrap_or("").to_owned(),
        );
        let outcome = match statement.error {
            Some(_) => "error",
            None => "ok",
        };
        self.series
            .statements
            .get_or_create(&StatementLabels {
                database: database.clone(),
                kind: kind.clone(),
                table: table.clone(),
                outcome: outcome.to_owned(),
            })
            .inc();
        let labels = KindLabels {
            database,
            kind,
            table,
        };
        self.series
            .statement_duration
            .get_or_create(&labels)
            .observe(statement.duration.as_secs_f64());
        if let Some(rows) = statement.rows {
            self.series.rows.get_or_create(&labels).inc_by(rows);
        }
    }

    fn committed(&self, database: &str, tables: &[&'static str]) {
        for table in tables {
            self.series
                .committed
                .get_or_create(&TableLabels {
                    database: database.to_owned(),
                    table: (*table).to_owned(),
                })
                .inc();
        }
    }
}

impl Plugin for Metrics {
    fn install(self, setup: &mut Setup<'_>) {
        let served = self.clone();
        setup
            .service(self.clone())
            .around(Hook(self.clone()))
            .observe(Arc::new(self.clone()))
            .route(Route::get(&self.path, move |call| {
                let metrics = served.clone();
                async move {
                    metrics.read_pools(&call.state.databases);
                    let mut answer = Answer::new(200);
                    answer.set_header(
                        "content-type",
                        "application/openmetrics-text; version=1.0.0; charset=utf-8",
                    );
                    answer.body = metrics.encode().into_bytes();
                    answer
                }
            }));
    }
}
