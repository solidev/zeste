# Metrics

Logs tell you what happened to one request. Metrics tell you how the
whole application behaves over time: how many requests each resource
gets, how long they take, how many fail, how many statements they run,
how busy the connection pools are. The `metrics` plugin counts all of
this and serves it at `/metrics`, in the format
[Prometheus](https://prometheus.io) reads. From there, Grafana or any
tool that reads Prometheus can draw it and raise alerts.

> **Coming from Django:** this is what `django-prometheus` does, with
> its middleware and its database wrapper. In zeste it is one plugin: it
> counts the resource calls with a hook, and the statements with an
> observer (see [Plugins](plugins.md)). It also counts the statements of
> jobs and commands, not only those of requests.

## Turning it on

Turn on the `metrics` feature of `zeste` in your `Cargo.toml` (the plugin
is the crate `zeste-metrics`, re-exported as `zeste::metrics`):

```toml
zeste = { version = "…", features = ["metrics"] }
```

Then install the plugin in `app()`:

```rust
// sample/src/lib.rs
.with(zeste::metrics::Metrics::new())
```

It reads no environment variable. Point Prometheus at the application's
`/metrics`.

## What you get

After a few requests to the railway, `/metrics` answers:

```text
GET /metrics
```

```text
zeste_requests_total{resource="stations",operation="list",method="GET",status="200"} 1
zeste_requests_total{resource="stations",operation="partial_update",method="PATCH",status="200"} 1
zeste_writes_committed_total{database="default",table="network_station"} 1
…
```

The answer is in the OpenMetrics text format
(`application/openmetrics-text`).

The series fall into three groups.

**The resource calls.** `zeste_requests_total` counts the calls, by
resource, operation, method and status. `zeste_request_duration_seconds`
is a histogram of their times, by resource, operation and method. The
`resource` label is the resource's path (`stations`), and the
`operation` label is the name the permission rules use (`list`,
`partial_update`, or an action's name).

A label is always a resource's path, never a request's path: there is one
series per route, not one per object. `GET /stations/1` and
`GET /stations/2` are both counted as `resource="stations",
operation="retrieve"`. This keeps the number of series small, which
Prometheus needs.

**The statements.** `zeste_statements_total` counts them, by database,
kind (`select`, `insert`, `update`, `delete`, `raw`), table, and outcome
(`ok` or `error`). `zeste_statement_duration_seconds` is a histogram of
their times. `zeste_rows_total` counts the rows read by a select, or
changed by a write. `zeste_writes_committed_total` counts the writes that
were kept, per table: a transaction that changes a table several times
counts once for that table, and a rolled-back write does not count.

**The connection pools.** `zeste_db_connections` says, for each server of
each database, how many connections are open, how many are idle, and
how many may be open at most. It is read each time `/metrics` is asked.

The durations are in seconds, in buckets from 1 ms to about 16 s.

`/metrics` keeps its path whatever the application's
[trailing slash](resources.md#trailing-slashes): Prometheus reads it at
the address it is given.

## Keeping `/metrics` private

`/metrics` is a route like the others: anyone who can reach the
application can read it. It needs no credentials, and it is not in the
OpenAPI document. Keep it private behind your proxy (a proxy that does
not forward it), or move it to another path:

```rust
.with(zeste::metrics::Metrics::new().path("/internal/metrics"))
```

## Adding series of your own

An application can add its own series to the same registry, so that they
are served at the same `/metrics`. The series types come from the
[`prometheus-client`](https://docs.rs/prometheus-client) crate, which
zeste re-exports in the version it serves:
`zeste::metrics::prometheus_client`
(no dependency of your own to keep in step).

[`Metrics`](api:zeste::metrics::Metrics) is cheap to clone, and its clones share one registry. So you
can register a series before installing the plugin:

```rust
use zeste::metrics::prometheus_client::metrics::counter::Counter;

let bookings = Counter::<u64>::default();
let metrics = zeste::metrics::Metrics::new();
metrics.register("bookings", "Seats booked", bookings.clone());

let app = bare_app().with(metrics);
// Later, where a seat is booked:
bookings.inc();
```

The name is prefixed with `zeste_`, like zeste's own series: this counter
is served as `zeste_bookings_total`.

The plugin is also a service, so code that runs inside a request can
find it:

```rust
let metrics = ctx.service::<zeste::metrics::Metrics>().unwrap();
```

Register each series once, when the application starts, not in each
request.

## What is not counted

The routes that are not resources do not go through the plugin's hook:
`/metrics` itself, `/status` and `/ready`, a plugin's routes, and routes
you added by hand with `Api::axum` or `Api::actix`. To count those, use
your web framework's own middleware.

## Reference

| Series | Labels |
| --- | --- |
| `zeste_requests_total` | `resource`, `operation`, `method`, `status` |
| `zeste_request_duration_seconds` | `resource`, `operation`, `method` |
| `zeste_statements_total` | `database`, `kind` (select, insert, update, delete, raw), `table`, `outcome` (ok, error) |
| `zeste_statement_duration_seconds` | `database`, `kind`, `table` |
| `zeste_rows_total` | `database`, `kind`, `table`: rows read, or changed |
| `zeste_writes_committed_total` | `database`, `table`: writes kept, a transaction counted once per table |
| `zeste_db_connections` | `database`, `server` (0 the primary, then the replicas), `state` (open, idle, max) |

Hand-written SQL has an empty `table` label, since zeste does not read
SQL.

| `Metrics::` | Meaning |
| --- | --- |
| [`new()`](api:zeste::metrics::Metrics::new) | the series above, served at `/metrics` |
| [`.path(path)`](api:zeste::metrics::Metrics::path) | serves them at `path` instead |
| [`.register(name, help, metric)`](api:zeste::metrics::Metrics::register) | adds a series of the application's own (its name prefixed with `zeste_`) |
| [`.encode()`](api:zeste::metrics::Metrics::encode) | the series as text, as `/metrics` answers them |
