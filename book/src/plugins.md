# Plugins

An application of some size soon wants more than its models and its
resources: metrics, a cache, a log of who called what, files, mail, jobs.
No application needs all of them, and many need none. In zeste, each of
these pieces is a **plugin**: a value that the application asks for, and
that adds what it needs to the application when it is installed.

A plugin you do not ask for costs nothing. Its code is behind a Cargo
feature, so it is not compiled and its dependencies are not downloaded.
And at run time, an application without plugins runs no hooks and no
observers at all.

> **Coming from Django:** a plugin plays the part of three things in
> Django. Like an app in `INSTALLED_APPS`, it can bring its own models,
> migrations, URLs and management commands. Like a middleware in
> `MIDDLEWARE`, it can run code around every request. And like a receiver
> of `post_save` or of `connection.execute_wrapper`, it can be told of
> every statement and of every committed write. The difference is that a
> plugin is one Rust value, given in one place, and it can only add what
> the plugin API lets it add.

## Enabling a plugin

Enabling a plugin takes two steps.

First, turn on its feature of the `zeste` crate in your `Cargo.toml`. The
railway, zeste's sample application, asks for most of them:

```toml
# sample/Cargo.toml
[dependencies]
zeste = { workspace = true, features = ["metrics", "audit", "cache-redis", "storage-s3", "images", "health", "docs", "mail-smtp", "mail-mailgun", "xlsx", "jobs"] }
```

Then install the plugin in the function that builds your application,
with `.with(..)`:

```rust
// sample/src/lib.rs (shortened)
pub fn app() -> zeste::Application {
    bare_app()
        .with(zeste::metrics::Metrics::new())
        .with(zeste::health::Health::new())
        .with(zeste::audit::Audit::new().body::<booking_api::reservations::ReservationResource>())
        .with(
            zeste::cache::Cache::from_env()
                .expect("ZESTE_CACHE_URL")
                .resource::<network_api::stations::StationResource>(std::time::Duration::from_secs(60)),
        )
        .with(
            zeste::storage::Storage::from_env()
                .expect("ZESTE_STORAGE")
                .sizes(zeste::images::Sizes::new()),
        )
        // … mail, exports, signing in, jobs, the docs …
}
```

`bare_app()` is the same application without any plugin: its models, its
resources, and how users sign in. The railway keeps both functions, so
that a test can start from the bare application and add only the plugin
it tests (see [Testing with plugins](#testing-with-plugins)).

Many plugins read their settings from the environment with a
`from_env()` constructor, as the cache and the storage do above. A value
they cannot read is refused when the application starts, in their own
words. [Settings](settings.md) lists every variable of every plugin.

A plugin is configured before it is installed. Its builder methods
(`Audit::new().body::<R>()`, `Mailer::…`, `Storage::…`) change the
plugin in place, so a builder method called on a plugin that was already
cloned or given to the application panics when the application starts,
with what to do: "an Audit was cloned or installed before this setting:
call the builder methods first, then clone it or give it to the
application". Keep a clone of a plugin, to use it in your own code, only
once it is configured. The mistake shows at the first run of anything,
`zeste check` included.

## The plugins zeste provides

A feature turns on the plugin, in `zeste-core` or in a crate of its own
(`zeste-metrics`), which `zeste` re-exports under the same name
(`zeste::metrics`): the table says which; an application writes the same
either way.

| Plugin | Feature of `zeste` | Chapter |
| --- | --- | --- |
| `/status` and `/ready` | `health` | [Health](health.md) |
| metrics for Prometheus | `metrics` (the crate `zeste-metrics`) | [Metrics](metrics.md) |
| the API's documentation: `/docs`, `/openapi.json`, each user's | `docs` (the crate `zeste-docs`) | [API documentation](docs.md) |
| a cache, its answers, `ETag` and 304 | `cache`, `cache-redis` (the crate `zeste-cache`) | [Cache](cache.md) |
| the audit log | `audit` (the crate `zeste-audit`) | [Audit log](audit.md) |
| CORS headers | none (needs the `axum` or `actix` adapter) | [CORS](cors.md) |
| mail: SMTP, Mailgun, templates, events | `mail`, `mail-smtp`, `mail-mailgun` (the crate `zeste-mail`) | [Mail](mail.md) |
| embeddings: an embedder, vectors filled from texts, search by meaning | `embed`, `embed-openai` (the crate `zeste-embed`) | [Vector search](vectors.md#embeddings) |
| jobs: scheduled, queued, on PostgreSQL | `jobs` (the crate `zeste-jobs`) | [Jobs](jobs.md) |
| events between processes, pushed to the browser (SSE) | `events` (the crate `zeste-events`) | [Events](events.md) |
| translated fields, the languages of a request | `i18n` | [Translated fields](models/translated-fields.md) |
| HTML pages, their templates, forms, error pages, fragments, the front end's files | `pages`, `embedded-assets` (the crate `zeste-pages`; with `i18n`: a path per language) | [Pages](pages/index.md) |
| lists as xlsx; CSV | `xlsx`; CSV needs none | [Exports](exports.md) |
| files on a disk or in S3 | `storage`, `storage-s3` (the crate `zeste-storage`) | [Files](files.md) |
| images: their size, galleries, logos, resized copies | `images` (the crate `zeste-images`) | [Images](images.md) |
| tracking, flags, markdown | `behaviours`, `markdown` | [Behaviours](behaviours.md) |
| signing in: tokens, passwords, codes | the `zeste-auth` crate | [Signing in](signing-in.md) |

**Since the plugins have crates of their own** (2026-12), an application
writes the same (`zeste::jobs`, `zeste::pages`…, the same features), with
these exceptions:

- the job that sends queued mail is given by its type:
  `Jobs::new().job::<zeste::mail::SendMail>()` (was `.mail()`);
- `zeste add pages` is a program of its own, `zeste-add-pages` (the crate
  `zeste-pages-cli`), installed by `cargo install zeste-pages-cli`;
- a plugin's setting about a resource (`Audit::skip::<R>()`,
  `Cache::resource::<R>(..)`) refuses, when the code compiles, a type
  that is neither a resource nor a view;
- a test written without `#[zeste::test]` imports what it reads of a
  plugin: `use zeste::mail::MailTest` for `t.mail()`, `use
  zeste::jobs::JobsTest` for `t.jobs()`.

Logging is not a plugin. zeste always writes its events through
`tracing`, and the application chooses who reads them (see
[Logging](logging.md)).

The rest of this chapter is for people who write a plugin of their own,
or who want to know how the plugins above work.

## Writing a plugin {#what-a-plugin-can-add}

A plugin is a type that implements the [`Plugin`](api:zeste::api::Plugin) trait. The trait has one
method, `install`, which is called once, when the application is built
(by `.with(..)`):

```rust
pub trait Plugin: Sized {
    fn install(self, setup: &mut Setup<'_>);
}
```

`install` receives a [`Setup`](api:zeste::api::Setup). The `Setup` is the only way a plugin can
change the application, and it only offers what a plugin may add. Here is
a complete plugin, from the railway's tests. It adds a service, a hook,
an observer and two routes:

```rust
// sample/tests/plugins.rs
use std::sync::Arc;
use zeste::api::{Answer, Plugin, Route, Setup};

struct Greeting(&'static str);

struct Test(Arc<Counter>);

impl Plugin for Test {
    fn install(self, setup: &mut Setup<'_>) {
        setup
            .service(Greeting("hello"))
            .around(Tag(self.0.clone()))
            .observe(Arc::new(Watch(self.0.clone())))
            .route(Route::get("/ping", |call| async move {
                let greeting = call.state.services.get::<Greeting>().map_or("", |g| g.0);
                Answer::value(200, &serde_json::json!({ "pong": greeting }))
            }))
            .route(Route::get("/echo/*", |call| async move {
                Answer::value(200, &serde_json::json!({ "rest": call.rest }))
            }));
    }
}
```

`Tag` and `Watch` are shown in the next sections. The application
installs it like any other plugin:

```rust
let app = sample::app().with(Test(counter.clone()));
```

```text
GET /ping
```

```json
{"pong": "hello"}
```

The methods of `Setup` are listed in the [reference](#reference). The
most common ones are:

- `service(value)`: a value that every request can reach, found by its
  type. A request finds it with `ctx.service::<Greeting>()`, a route with
  `call.state.services.get::<Greeting>()`. There is one service per type.
- `around(hook)`: a *hook* that runs around every call of a resource.
- `observe(observer)`: an *observer* told of every statement and of every
  committed write.
- `route(route)`: a route that is not a resource, such as `/metrics`.

The application can share a value of its own in the same way, without a
plugin: `.service(value)` on the [`Application`](api:zeste::Application), found with
`ctx.service::<T>()`.

### The variables a plugin reads

A plugin that reads environment variables declares them when it is
installed, with `Setup::variables`. A variable named `ZESTE_…` that is set
and that nothing in the application reads (a misspelt name) is then a
warning in the log at start-up, and a note of `zeste check`
([Settings](settings.md#what-happens-when-a-variable-is-wrong)):

```rust
// crates/zeste-core/src/mail.rs, in the mailer's `install`
setup.variables(&["ZESTE_MAIL_URL", "ZESTE_MAIL_FROM", "ZESTE_MAIL_REDIRECT"]);
```

Read the variables with [`zeste::db::settings`] (`text`, `parsed`, `flag`):
a value that cannot be read is then an error that names the variable
and says what was expected, in the same words as zeste's own settings.

## Running code around every call {#around-every-call}

A *hook* is the plugin's middleware. It sees every call of every
resource, and it decides when to call the rest of the chain.

Both web frameworks (axum and actix-web) read an HTTP request into
zeste's own `Request`. They hand it to one function that authenticates
the request, runs the hooks, serves the resource, and returns an
[`Answer`](api:zeste::api::Answer). The framework then writes the answer back. A hook is therefore
written once, in zeste's own terms, and works with both frameworks. It is
not compiled again for each resource.

A hook implements [`Around`](api:zeste::api::Around):

```rust
// sample/tests/plugins.rs (shortened)
use zeste::api::{Answer, Around, BoxFuture, Call, Next};

struct Tag;

impl Around for Tag {
    fn around<'a>(&'a self, call: &'a Call<'a>, next: Next<'a>) -> BoxFuture<'a, Answer> {
        Box::pin(async move {
            let mut answer = next.run(call).await;
            answer.set_header("x-resource", call.path());            // "stations"
            answer.set_header("x-operation", call.operation.name()); // "list"
            answer
        })
    }
}
```

`next.run(call)` runs the hooks that come after this one, then the
resource. With this hook, a list of the stations is answered with two
more headers:

```text
GET /stations

HTTP/1.1 200 OK
x-resource: stations
x-operation: list
```

A hook can do three kinds of things:

- **answer without calling `next`**: the cache does this when it has the
  answer already;
- **change the answer** that `next` returned: add a header, such as an
  `ETag`;
- **look at the call and time it**: metrics and the audit log do this.

The hooks run in the order the plugins were given to the application.
The first one given is the outermost: it runs first, and it sees the
answer last. Order matters when a hook answers by itself. For example,
when the cache answers from its store, the hooks given after it do not
run for that call.

The [`Call`](api:zeste::api::Call) a hook receives describes the call in zeste's words: which
resource, which operation, which object, who asks. Its fields and methods
are listed in the [reference](#reference).

A hook only sees the calls of resources. Routes that are not resources
(a plugin's `/metrics`, or routes added by hand with `Api::axum` or
`Api::actix`) do not go through the hooks.

> **Coming from Django:** a Django middleware sees every HTTP request,
> including the admin and static files. A zeste hook sees resource calls
> only, and it sees them already parsed: you do not need to match the
> URL to know which resource is called.

## Being told of every statement {#beside-every-statement}

An *observer* is told of the work of the database, whoever asked for it:
a request, a job, or a command. It implements [`Observe`](api:zeste::db::observe::Observe):

```rust
// zeste::db::observe
pub trait Observe: Send + Sync + 'static {
    fn statement(&self, statement: &Statement<'_>) {}
    fn committed(&self, database: &str, tables: &[&'static str]) {}
}
```

Both methods have a default body, so an observer implements only what it
needs. The railway's test observer counts statements and remembers the
tables that were written:

```rust
// sample/tests/plugins.rs
use zeste::db::observe::{Observe, Statement};

struct Watch(Arc<Counter>);

impl Observe for Watch {
    fn statement(&self, _: &Statement<'_>) {
        self.0.statements.fetch_add(1, Ordering::SeqCst);
    }

    fn committed(&self, _: &str, tables: &[&'static str]) {
        self.0.committed.lock().unwrap().extend_from_slice(tables);
    }
}
```

`statement` is called after each statement that a [`Db`](api:zeste::db::Db) runs. The
[`Statement`](api:zeste::db::observe::Statement) says its kind (`select`, `insert`, `update`, `delete`, or
`raw`), its table, the database, how long it took, how many rows it read
or changed, and whether it failed.

`committed` is called when a write is kept, with the tables it changed:

- inside a transaction, when the transaction commits, not before;
- never when the transaction is rolled back;
- at once for a write outside a transaction.

So a `PATCH /stations/1` that succeeds tells the observer
`["network_station"]`, and a `PATCH` refused with a 400 tells it nothing.

Both methods run on the task that ran the statement. They must be quick,
and hand anything slow to a task of their own (the cache spawns one).

**Hand-written SQL.** zeste does not read SQL, so a statement written by
hand is reported with no table. When such code writes a table, it says
so, so that the observers (the cache in particular) know:

```rust
db.wrote("network_station");
```

Inside a transaction, this is told when the transaction commits.

> **Coming from Django:** `committed` is close to
> `transaction.on_commit` combined with `post_save`, but it is per
> table, not per object, and it also sees bulk updates and deletions.

## Options on a resource {#options-on-a-resource}

Some plugins are set per resource: the cache keeps some resources and
not others, and the audit log keeps the body of some calls. There are
two places to say it.

In the application, when the plugin is built:

```rust
zeste::cache::Cache::from_env()
    .expect("ZESTE_CACHE_URL")
    .resource::<StationResource>(Duration::from_secs(60))
```

The first is typed: `R` must be a resource or a view (`Host`), else the
code does not compile (`` `Station` is not a resource, nor a view ``), and
a plugin of yours sets its resources the same way (`fn
skip<R: zeste::api::Host>(self)`). A trait the resource would implement
(`impl Audited for StationResource`) is not possible: the plugin sees the
resource behind its type, and Rust has no way to ask whether a type
implements a trait without naming it.

Or on the resource itself, with `options(..)`, checked by `zeste check`
(a value the deployment may change, read at run time):

```rust
// sample/crates/fleet/fleet-api/src/trains/views.rs
#[derive(Resource)]
#[resource(
    model = Train,
    path = "trains",
    out = TrainOut,
    filters = TrainFilters,
    input = TrainIn,
    delete,
    options(cache_ttl = 30, cache_by = "mode")
)]
pub struct TrainResource;
```

The [`Resource`](api:derive@zeste::Resource) derive keeps the options as they are written, without
knowing what they mean. A value can be an integer, a string or a
boolean, and a bare name (`audit`) means `true`. The plugin
reads them at run time, with `call.option("cache_ttl")`.

When the application and the resource both set the same thing, the
application wins.

Each plugin declares the options it reads, with `setup.option(name,
kind, about)`. `zeste check` and `zeste::testing::check` hold the
resources to them, and so does a warning when the application starts:
an option no installed plugin reads (`cache_tll`, or `cache_ttl` without
the cache) is reported, and so is a value of another kind
(`cache_ttl = "30"`), or a name the plugin does not know
(`cache_by = "group"`). The options zeste's plugins read are:

| Option | Plugin | Value |
| --- | --- | --- |
| `cache_ttl` | [cache](cache.md) | seconds, an integer |
| `cache_by` | [cache](cache.md) | `"user"`, `"groups"`, `"mode"` or `"everyone"` |
| `audit` | [audit log](audit.md) | `"skip"`, `"skip_reads"`, `"body"` or `"no_body"` |

## A plugin in its own crate {#own-crate}

Everything above is zeste's public API: a plugin needs nothing of zeste's
insides, and can live in a crate of its own, to share between
applications or to publish. [A plugin in its own crate](plugin-crate.md)
writes one step by step (its dependencies, its column type, its domain
and migrations, its typed settings, its hook, its command, what a test
reads of it), from a plugin of zeste's repository that the build tests.
[Commands and tools of your own](plugin-commands.md) adds commands: to
the application's line by feature, and to the `zeste` tool, as cargo
does, by a program `zeste-xyz` on the `PATH`.

## Testing with plugins

The railway tests each plugin in `sample/tests/plugins.rs`, together with
a plugin of the test's own (the `Test` plugin above). A test that wants
an application without plugins, or with only one, starts from
`bare_app()`:

```rust
let app = sample::bare_app().with(zeste::cache::ETags);
```

## Reference

### `Setup`

| `setup.` | What it adds |
| --- | --- |
| [`service(value)`](api:zeste::api::Setup::service) | a value the requests share, found by its type: [`ctx.service::<Storage>()`](api:zeste::api::Ctx::service) |
| [`service_shared(arc)`](api:zeste::api::Setup::service_shared) | the same, for a value the plugin keeps a handle on |
| [`find::<T>()`](api:zeste::api::Setup::find) | (reads) a service given before, by another plugin or by the application |
| [`around(hook)`](api:zeste::api::Setup::around), [`around_shared(arc)`](api:zeste::api::Setup::around_shared) | a hook around every call of a resource |
| [`observe(observer)`](api:zeste::api::Setup::observe) | an observer of every statement, and of what each committed write changed |
| [`models(domain)`](api:zeste::api::Setup::models) | models of its own: tables and migrations, applied with the application's |
| [`api(api)`](api:zeste::api::Setup::api) | resources of its own |
| [`route(route)`](api:zeste::api::Setup::route) | a route that is not a resource (`/metrics`), served by both web frameworks |
| [`fallback(handler)`](api:zeste::api::Setup::fallback) | what answers a request no route serves (the pages' 404 page); one per application |
| [`command(name, about, run)`](api:zeste::api::Setup::command) | a command of the application's command line (`cache-clear`): `run` is `async |cmd: CommandInput|`, as an application's command (`cmd.app`, `cmd.args`, `cmd.db()?`; [`cmd.ask(..)`](api:zeste::api::CommandInput::ask) and [`cmd.ask_secret(..)`](api:zeste::api::CommandInput::ask_secret) for its questions, [`cmd.var(..)`](api:zeste::api::CommandInput::var) for a variable, which a test gives with `t.command(..)`), its error a [`CommandError`](api:zeste::api::CommandError) that `?` makes of any |
| [`health(name, check)`](api:zeste::api::Setup::health) | a readiness check, run by [`/ready`](health.md) |
| [`wrap_auth(f)`](api:zeste::api::Setup::wrap_auth) | wraps how requests sign in, given the authenticator to fall back on: what [zeste-auth](signing-in.md) does. Applied when the application starts, over its `.auth(..)` wherever it is given, and over the wrappers of the plugins given before |
| [`format(format)`](api:zeste::api::Setup::format) | a format lists can be exported in (`?format=xlsx`): see [Exports](exports.md) |
| [`option(name, kind, about)`](api:zeste::api::Setup::option) | a resource option the plugin reads ([`OptionKind::Bool`](api:zeste::api::plugin::OptionKind::Bool), `Int` or `Str`): what `check` holds the resources' `options(..)` to |
| [`describe(f)`](api:zeste::api::Setup::describe) | what its routes add to the OpenAPI document |
| [`problems(f)`](api:zeste::api::Setup::problems) | a check of the application as it is put together, run by `zeste check` (and the tests' `zeste::testing::problems`, and the start's log): zeste-auth's routes that send mails, without a mailer |
| [`warnings(f)`](api:zeste::api::Setup::warnings) | the same, said by `zeste check` as a warning, not refused: the cache shared on granted objects |
| [`on_test(hook)`](api:zeste::api::Setup::on_test) | what it changes of the state a test serves with (`zeste::testing::Test` runs it): the mailer's memory, a count of the test's own ([A plugin in its own crate](plugin-crate.md#installing-what-it-adds-to-the-application)) |
| [`listed(title, f)`](api:zeste::api::Setup::listed) | routes it serves itself, listed by `zeste routes` under `title` (the pages, under "(the pages)") |
| [`variables(&names)`](api:zeste::api::Setup::variables) | the environment variables it reads: they are not said to be unread ([Settings](settings.md)) |

### `Call`

| `call.` | What it is |
| --- | --- |
| [`path()`](api:zeste::api::Call::path) | the resource's path, the same for every object: `stations`; a [view's](views.md): `dashboard` |
| [`kind()`](api:zeste::api::Call::kind) | a resource, a view or an endpoint ([`Kind`](api:zeste::api::Kind)) |
| [`operation`](api:zeste::api::Call::operation) | `List`, `Retrieve`, `Create`, `Update { partial }`, `Destroy`, or `Action { name, method, cached, reads, status }`, a view's actions included |
| [`operation.name()`](api:zeste::api::Operation::name) | the name the permission rules use: `list`, `partial_update`, an action's name |
| [`operation.writes()`](api:zeste::api::Operation::writes) | may the call change something? (a GET action does not) |
| [`operation.may_be_kept()`](api:zeste::api::Operation::may_be_kept) | may its answer be kept: a list, a retrieve, a `cached` GET action |
| [`id`](api:zeste::api::Call::id) | the object of a retrieve, an update, a deletion, or a detail action |
| [`parents()`](api:zeste::api::Call::parents), [`form()`](api:zeste::api::Call::form) | on a [nested route](nested-routes.md), each parent's segment and key (`[("station", "3")]`), and the form's name; `path()` is then the form's (`stations/{station}/notes`) |
| [`params`](api:zeste::api::Call::params) | the query parameters |
| [`request`](api:zeste::api::Call::request) | the method, the full path, the query string, the headers, the client's address (`peer`), the body |
| [`header(name)`](api:zeste::api::Call::header) | a header of the request (`name` in lower case) |
| [`user()`](api:zeste::api::Call::user) | who asks, once authenticated |
| [`ctx`](api:field@zeste::api::Call::ctx) | the context the call is served in, or the error if the credentials are wrong; [`ctx()`](api:method@zeste::api::Call::ctx) gives it as an `Option` |
| [`option(name)`](api:zeste::api::Call::option) | an option of the resource ([above](#options-on-a-resource)) |
| [`export_format()`](api:zeste::api::Call::export_format) | the export format the request asks for (xlsx, CSV), if any |
| [`tables()`](api:zeste::api::Call::tables) | the tables its answer read: what a cache keeps it by |
| [`served`](api:zeste::api::Call::served) | the resource or the view: its tables, its rules, its options |
| [`state`](api:zeste::api::Call::state) | the application's state: its databases, its services |

### `Answer`

An [`Answer`](api:zeste::api::Answer) has a `status`, `headers` (names in lower case) and a `body`
of bytes. [`Answer::new(status)`](api:zeste::api::Answer::new), [`Answer::json(status, bytes)`](api:zeste::api::Answer::json),
[`Answer::value(status, &json)`](api:zeste::api::Answer::value) and [`Answer::error(&api_error)`](api:zeste::api::Answer::error) build one;
[`header(name)`](api:zeste::api::Answer::header) reads a header and [`set_header(name, value)`](api:zeste::api::Answer::set_header) sets or
replaces one.

### `Route`

[`Route::get(path, handler)`](api:zeste::api::Route::get), [`Route::post(path, handler)`](api:zeste::api::Route::post), [`Route::patch(path, handler)`](api:zeste::api::Route::patch) and
[`Route::new(method, path, handler)`](api:zeste::api::Route::new) build a route; two routes may share
a path with different methods (zeste-auth's `GET` and `PATCH /auth/me`). A path that ends with `/*` (`/media/*`) matches everything below
it, and the handler finds what matched in [`call.rest`](api:zeste::api::RouteCall::rest). The handler
receives a [`RouteCall`](api:zeste::api::RouteCall) with the application's `state`, the `request`, and
`rest`. [`call.error(&api_error)`](api:zeste::api::RouteCall::error) answers an error in the
request's language (`Accept-Language`, among the application's), as the API does;
`Answer::error` says it in English. A route does not go through the hooks and is not authenticated:
[`call.state.ctx(call.request.header("authorization"))`](api:zeste::api::AppState::ctx) authenticates it as a
resource is, when it needs the user.

A route is served at its path as it is written, whatever the
application's [trailing slash](resources.md#trailing-slashes): right for
what is not the API (`/metrics`, files). A route that the API's clients
call ends as the resources do with
[`.follows_trailing_slash()`](api:zeste::api::Route::follows_trailing_slash):
`Route::post("/auth/token", …).follows_trailing_slash()` is served at
`/auth/token/` under `TrailingSlash::Always`, and `/auth/token` is then a 404. A
path with a tail (`/docs/*`) keeps it, and the request's path below it
must end as the setting says (`/docs/network/`). Its description in the
OpenAPI document ([`Setup::describe`](api:zeste::api::Setup::describe))
writes the same form with
`document.trailing_slash().apply("/auth/token")`.

A route is not [throttled](throttling.md) unless it asks:
[`.throttled()`](api:zeste::api::Route::throttled) counts it in the
application's budget, its user read from its credentials. A plugin that
counts its own way (zeste-auth's attempts, per account) uses the throttle's
counters: [`call.state.throttling()`](api:zeste::api::AppState::throttling)
gives the [`Throttling`](api:zeste::api::throttle::Throttling), whose
[`count(key, rate)`](api:zeste::api::throttle::Throttling::count) counts a
request under a key of its own and answers a
[`Verdict`](api:zeste::api::throttle::Verdict) (`.answer()` is the 429), and
[`call.state.client_address(&call.request)`](api:zeste::api::AppState::client_address)
the client's address through the application's trusted proxies.
