# Audit log

The `audit` plugin logs the calls made to the API, reads included: one
entry per resource call, in a table of the database, where you can query
it with SQL. It answers questions such as who deleted this reservation,
which client calls this resource a thousand times an hour, which user
has not signed in for months.

It is a log of the calls, not a history of the objects: an entry keeps
the request (at most its body), never the object as it was before or
after the change.

An entry says:

- what was called: the method, the URL, the resource, the operation, the
  object, the query parameters;
- by whom: the user, the client's addresses, its user agent, the
  referrer;
- when it was called, how long it took, and what status it answered;
- for the resources that ask for it, the body of the request.

> **Coming from Django:** "audit" here is not what `django-auditlog` or
> `django-simple-history` do: they keep each object's changes, its
> versions, from the models' saves. zeste's `audit` logs requests, the
> reads as much as the writes, as a request-logging package does
> (`django-request`, `drf-api-tracking`'s `LoggingMixin`), or a
> middleware written by hand that saves a row per request. Unlike most of
> them, zeste's plugin never slows a request down: it writes in the
> background, in batches.

## Turning it on

Turn on the `audit` feature of `zeste` in your `Cargo.toml` (the plugin is
the crate `zeste-audit`, which `zeste` re-exports as `zeste::audit`):

```toml
zeste = { version = "…", features = ["audit"] }
```

Then install the plugin in `app()`:

```rust
// sample/src/lib.rs
.with(zeste::audit::Audit::new().body::<booking_api::reservations::ReservationResource>())
```

The railway logs every call, and keeps the body of the calls to the
reservations. The plugin reads no environment variable.

The plugin brings its own table, `zeste_audit`, with its migration. Run
`migrate` once after installing it:

```text
$ cargo run -p sample -- migrate
```

From then on, each call adds a row. For example, after a client changed a
reservation:

```sql
SELECT timestamp, method, url, operation, status, user_id FROM zeste_audit ORDER BY id DESC LIMIT 1;
```

```text
 timestamp              | method | url                  | operation      | status | user_id
------------------------+--------+----------------------+----------------+--------+---------
 2026-11-27 10:00:00+00 | PATCH  | /journeys/12         | partial_update |    200 |       3
```

## Choosing what is logged {#what-is-logged}

For each resource, the plugin uses one of five *levels*:

| Level | What is logged |
| --- | --- |
| `NoBody` | every call, without its body (the default) |
| `Body` | every call, with its body |
| `SkipReads` | the writes only, not the lists, retrieves and GET actions |
| `WriteBodies` | the writes only, with their body: who changed what, without a row per read |
| `Skip` | nothing |

You choose the level in the application, when the plugin is built:

```rust
use zeste::audit::{Level, Audit};

Audit::new()
    .body::<ReservationResource>()      // Body
    .skip_reads::<StationResource>()    // SkipReads
    .write_bodies::<JourneyResource>()  // WriteBodies
    .skip::<RegionResource>()           // Skip
    .default_level(Level::NoBody)       // the resources that say nothing
```

Or on the resource itself, with `options(audit = "…")` (see
[Plugins](plugins.md#options-on-a-resource)). The values are `"skip"`,
`"skip_reads"`, `"write_bodies"`, `"body"` and `"no_body"`:

```rust
#[resource(model = Region, path = "regions", out = RegionOut, /* … */ options(audit = "skip"))]
pub struct RegionResource;
```

When the application and the resource both say something, the
application wins.

One action can be taken out, whatever the level of its resource: a
preview asked at each pause of the typing, sent by `POST` and changing
nothing.

```rust
Audit::new()
    .write_bodies::<ArticleResource>()
    .skip_action::<ArticleResource>("preview")
```

The name is an action's, or an operation's (`"list"`,
`"partial_update"`). `zeste check` refuses one the resource does not have,
and a resource the application does not mount.

### Bodies, and their secrets

A body is kept without its secrets. The fields named `password`, `token`
and `secret` are removed, at any depth, whatever their case. Add your
own with `Audit::secret`:

```rust
Audit::new().body::<ReservationResource>().secret("iban")
```

A body larger than 16 KiB is not kept: only its size is, as
`{"truncated": 20480}`. A body that is not JSON (a form with files) is
not kept either: only its size is, as `{"not_json": 104857}`.

### The client's address

The address logged is the client's, as the server sees it. Behind a
proxy, that is the proxy's address. The real client's address is then
in the `X-Forwarded-For` header, which the proxy sets. But any client can
send that header, so the plugin only reads it from peers you trust. By
default, those are the application's trusted proxies, which the
[throttle](throttling.md#trusted-proxies) and zeste-auth read too:

```rust
// the application's, for every part that reads an address:
Application::new(..).trusted_proxies(["10.0.0.0/24".parse::<Proxy>()?])
// the audit log's own, over the application's:
Audit::new().trusted_proxies(["10.0.0.5".parse::<Proxy>()?])
// from any peer, when every request comes through a proxy that sets it:
Audit::new().behind_proxy()
```

The entry's `ips` then lists the addresses of `X-Forwarded-For`, then
the peer's.

## Written without slowing the requests {#written-without-waiting}

A request does not write its own entry. It puts the entry in a channel,
and a task writes the entries in batches: every second, or every 500
entries, whichever comes first. Change both with `Audit::batches`.

The channel has a bounded size (10,000 entries by default). When it is
full, because the database is slow or down, new entries are dropped and
counted: a request is never slowed by its own log. The plugin logs a
warning under the target `zeste::audit` for the first entry dropped, and
then every 1,000. `audit.dropped()` gives the count. A batch that cannot
be written is lost, and logged as an error.

`audit.flush().await` waits until every entry logged so far is written:
use it in a test, or before a process stops. The plugin is a service, so
you find it with `ctx.service::<zeste::audit::Audit>()`, or keep a clone
of it before installing it (its clones share one channel), once its
builder methods are called: a builder method called after a clone panics
at start-up ([Plugins](plugins.md#the-plugins-zeste-provides)).

## Where the entries go {#where}

By default, the entries go into the plugin's own table, `zeste_audit`.
The plugin adds a *domain* of the same name to the application: its
migration is applied with the application's, by `migrate` (see
[Migrations](migrations.md)).

The table grows forever unless you prune it. The plugin adds a command
for that, which deletes the entries older than a number of days (90 by
default):

```text
$ cargo run -p sample -- audit-prune --days 90
1234 entries deleted
```

Run it from a scheduled job or from cron.

### A sink of your own

An application that has a log table already (from a Django
application it replaces, for example), or that wants its entries
elsewhere, gives a *sink* of its own: a type that writes a batch of
entries.

```rust
use zeste::api::BoxFuture;
use zeste::db::Db;
use zeste::audit::{Entry, Sink, Audit};

struct Logs;

impl Sink for Logs {
    fn write<'a>(&'a self, db: &'a Db, entries: &'a [Entry]) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move { /* insert into your own table, or push to Redis */ Ok(()) })
    }
}

.with(Audit::new().sink(Logs))
```

With a sink of your own, the plugin's table is not created, and the
`audit-prune` command is not added.

## What is not logged

The routes that are not resources are not logged: `/status`, `/ready`,
`/metrics`, a plugin's routes, and routes added by hand.

The audit log is a hook (see [Plugins](plugins.md#around-every-call)).
A hook given before it that answers by itself stops the call before it
reaches the audit log: this is what the [cache](cache.md) does when it
answers from its store. To log the calls the cache answers too, give the
audit plugin before the cache.

## Reference

| `Audit::` | Meaning |
| --- | --- |
| [`new()`](api:zeste::audit::Audit::new) | every call logged, without its body, into `zeste_audit` |
| [`.level::<R>(level)`](api:zeste::audit::Audit::level) | what is logged of `R` |
| [`.body::<R>()`](api:zeste::audit::Audit::body), [`.write_bodies::<R>()`](api:zeste::audit::Audit::write_bodies), [`.skip_reads::<R>()`](api:zeste::audit::Audit::skip_reads), [`.skip::<R>()`](api:zeste::audit::Audit::skip) | the same, for each level |
| [`.skip_action::<R>("preview")`](api:zeste::audit::Audit::skip_action) | nothing of one action of `R`, or one of its operations |
| [`.default_level(level)`](api:zeste::audit::Audit::default_level) | what is logged of the resources that say nothing (`NoBody` by default) |
| [`.secret(field)`](api:zeste::audit::Audit::secret) | a field never kept from a body, at any depth |
| [`.trusted_proxies(vec![…])`](api:zeste::audit::Audit::trusted_proxies) | `X-Forwarded-For` is read from these peers only (the application's by default) |
| [`.behind_proxy()`](api:zeste::audit::Audit::behind_proxy) | `X-Forwarded-For` is read from any peer |
| [`.batches(batch, interval, capacity)`](api:zeste::audit::Audit::batches) | entries written by `batch` (500), at least every `interval` (1 s); past `capacity` waiting (10,000), they are dropped |
| [`.sink(sink)`](api:zeste::audit::Audit::sink) | writes the entries with `sink`, not into `zeste_audit` |
| [`.dropped()`](api:zeste::audit::Audit::dropped), [`.written()`](api:zeste::audit::Audit::written) | how many entries were dropped, and written |
| [`.flush().await`](api:zeste::audit::Audit::flush) | waits until the entries logged so far are written |

| Column of `zeste_audit` | Meaning |
| --- | --- |
| `timestamp` | when the call started |
| `method` | `GET`, `POST`… |
| `url` | the path and its query string |
| `resource` | the resource's path (`stations`), or the [view's](views.md) (`dashboard`) |
| `operation` | `list`, `retrieve`, `create`, `update`, `partial_update`, `destroy`, or an action's name |
| `object` | the object's id, for a call on one object |
| `params` | the query parameters, as an object of lists |
| `status` | the status answered |
| `duration` | in microseconds |
| `user_id` | the user, when signed in |
| `ips` | the client's addresses |
| `user_agent`, `referrer` | the request's `User-Agent` and `Referer` |
| `data` | the body, when the resource's level is `Body` or `WriteBodies` |

| Command | Meaning |
| --- | --- |
| `audit-prune [--days N]` | deletes the entries older than `N` days (90 by default) |

The rows of `zeste_audit` are the model [`zeste::audit::AuditRow`], and the
default sink is [`zeste::audit::TableSink`]. [`zeste::audit::prune(db, days)`](api:zeste::audit::prune)
does what the command does.
