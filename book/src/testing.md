# Testing an application

A test of a zeste application is a Rust test that starts from a database,
calls the API as a client would, and checks what it answers. Django gives
`TestCase` for the database and DRF gives `APIClient` for the calls; zeste
gives both in [`zeste::testing`], behind the feature `testing`:

- `#[zeste::test]`, a test given a [`Test`](api:zeste::testing::Test): the
  application, a database the test may write, users, the mail and the
  jobs;
- a [`Client`](api:zeste::testing::Client) that serves each request in
  process, through zeste's own routing, and **holds each answer to the
  OpenAPI document**;
- typed calls, which read an answer back as the resource's output.

The examples on this page are the sample's tests
(`sample/tests/testing.rs`, `mail.rs`, `jobs.rs`); they run with `make
test`.

## A first test

```rust
// sample/tests/testing.rs
{{#include ../../sample/tests/testing.rs:client}}
```

`t.user("carol2")` creates a user in the application's user model, through
[zeste-auth](signing-in.md). `as_user` sends every request as that user,
without a token or a password (DRF's `force_authenticate`). A request is
written as with any HTTP client and awaited; `assert_status(201)` fails
the test with the request, the status and the answer's body, which is
what you want to read when it fails.

The feature is asked for in the tests' dependencies only, so the
application does not carry it. `zeste new` writes it:

```toml
# app/Cargo.toml
[dev-dependencies]
zeste = { workspace = true, features = ["testing"] }
```

A project made before needs that line; without it, `#[zeste::test]` says
so when the test compiles.

## Two ways to isolate a test

> **Coming from Django:** `#[zeste::test]` is a `TestCase`;
> `#[zeste::test(schema)]` is a `TransactionTestCase`.

**By default, a test runs in a transaction rolled back at its end.** The
first test of a test binary creates a PostgreSQL schema, migrates it with
the application's migrations, and runs its seed (`seed = "file.sql"`) in
it, once; every test then opens one connection to it, in a transaction
that is never committed. What the test writes, it sees; the next test
does not. The tests run in parallel. The schema is named after the binary
and a hash of the migrations and the seed, and kept: the next run starts
from it, and a change of the migrations or of the seed makes another one.
Its name may take the 63 bytes PostgreSQL keeps of one: a schema your code
makes beside it, named after it with a suffix (`…_staging`), can be cut
to the same name. Put a prefix before it, and cut the rest yourself.

Inside the test, zeste's own transactions still work. Every write of a
resource is a transaction (`db.begin()`, then a commit): on the test's
connection it is a *savepoint*, released or rolled back as the
transaction would be. A statement outside any transaction has a savepoint
of its own too, so that a write the database refuses (a unique index, a
key that points nowhere) is an error the test can check, and the test
goes on. (Django's `TestCase` aborts the whole transaction there.)

**`#[zeste::test(schema)]` gives the test a schema of its own**, migrated
and seeded for it, on a pool of connections, where every commit is a
commit:

```rust
// sample/tests/testing.rs
{{#include ../../sample/tests/testing.rs:schema}}
```

It is kept after the test, to look at, and made again at its next run.
Use it for what one connection in one transaction cannot show:

- **concurrency**: two transactions racing for the last seat, `FOR
  UPDATE SKIP LOCKED`, advisory locks (on one connection a lock is always
  granted);
- **a worker** that takes jobs from its own task, or anything spawned
  that writes after the request;
- **the pool**: [`Db::pool_status`](api:zeste::prelude::Db::pool_status)
  is `None` on a test's connection, and the metrics count commits that
  are savepoints;
- **replicas and several databases**: a second connection would not see
  the test's rows. They are refused in words in a test's transaction
  (`Cluster::replica`, `Databases::with`);
- **time**: `now()` in SQL is the transaction's start, the same for the
  whole test. zeste's own SQL (the jobs) reads `statement_timestamp()`;
  your SQL may need it too;
- **a password hashed again** at a sign-in: in a test's transaction it is
  not (a test user's password has a few iterations, a debug build takes
  seconds for today's).

What it costs, on the sample (PostgreSQL 18, a debug build):

| | a test's set-up, the application built |
| --- | --- |
| a transaction on the shared schema | about 25 ms |
| a schema of its own, migrated and seeded | about 215 ms |

The sample's suite took 39 s with a schema per test. Its tests now run in
a transaction, but for 11 in a schema of their own: it takes 19 s, with 24
tests more (179, 143 of them on a database).

**Keys come from sequences**, and a sequence does not roll back: the next
test's first station is not 7 when an earlier test created one. A test
reads the key its write made from the answer, rather than writing it
down:

```rust
// sample/tests/common/api_cases.rs
let (status, body) = c.send_as(STAFF, "POST", "/stations", nantes).await;
assert_eq!(status, 201, "{body}");
// Its key, as the sequence gave it: read, not written down.
let station = body["id"].as_i64().expect("an id");
```

(Django's `TestCase` has the same; it has `reset_sequences` for a
`TransactionTestCase`.)

## Data: the seed and the fixtures

- `#[zeste::test(seed = "../seed.sql")]`: SQL run once on the shared
  schema (on a schema of its own, for each test). The path is the test
  file's, as `include_str!` reads it: the file is in the test binary.
- `#[zeste::test(sql = "fixtures/stations.sql")]`, several if need be: SQL
  run in the test's transaction before it starts (Django's fixtures,
  `loaddata`). The tutorial's are
  [there](tutorial/part6-actions-tests.md#testing).
- `t.sql("INSERT …").await` in the test itself; or the models,
  `t.db.insert(..)`, as any code does.
- `t.user("alice")` and its builder: `.staff()`, `.superuser()`,
  `.groups(["drivers"])` (groups that exist: the seed's), `.password(..)`,
  `.email(..)`, `.inactive()`, then awaited. It needs zeste-auth's plugin,
  which knows the user model; an application without it signs its
  requests with `as_identity`.

There are no factories (`model_bakery`, `factory_boy`): a row is an insert.

## The client

`t.client()` is anonymous. Each method gives another client, the first
one unchanged:

| | |
| --- | --- |
| `.as_user(&user)` | every request as that user, zeste-auth's `Authenticate` not asked |
| `.as_identity(Identity { .. })` | every request as that [`Identity`](api:zeste::api::Identity), whatever the application's `Authenticate` |
| `.token(t)` | `Authorization: Bearer t`, read by the application as a server's request |
| `.sign_in(username, password).await` | `POST /auth/token` (zeste-auth, wherever its prefix puts it), its access token kept, and its refresh token for `.logout()` |
| `.header(name, value)` | a header on every request |
| `.unchecked()` | its answers not held to the document |

```rust
// sample/tests/testing.rs
{{#include ../../sample/tests/testing.rs:identity}}
```

A request is `client.get(path)`, `.post`, `.put`, `.patch`, `.delete`, or
`.request(method, path)`; before it is awaited:

- `.query(&[("page_size", "2")])`, `.param(name, value)`, or
  `.params(&parameters)`, a struct whose fields are the parameters (a
  list joined by commas, a `None` left out);
- `.json(&body)`, `.multipart(Multipart::new().text(..).file(..))` (a
  form with files), `.body(content_type, bytes)`;
- `.header(..)`, `.token(..)`, `.as_user(..)`, `.peer(address)` (the
  client's address, for a sign-in by address);
- `.unchecked()`.

The [`Response`](api:zeste::testing::Response) has `.status()`,
`.json()` (a `serde_json::Value`), `.json_as::<T>()`, `.text()`,
`.bytes()`, `.header(name)`, `.headers()`, and `.assert_status(n)`.
`json_as` reads the body as `T`; **a key of the answer that `T` does not
read fails the test**, as a missing or mistyped one does: an answer with
a field the test did not expect is what a test should see.

The client serves requests as the adapters do, through the same pipeline
(the authentication, the plugins' hooks, the resource), without a socket
and without axum or actix-web: zeste's routing answers 404 for a path it
does not serve, 405 for a method it does not answer there, 413 for a
body too large. What a framework adds around zeste (CORS, a middleware of
your own) is not there: test it with the router (`app.router(state)` and
`tower`'s `oneshot`, as the sample's `cors.rs` does).

The routes given to `.axum(..)` are served too, by the application's
router, for a path or a method zeste's own routes do not answer:
`client.get("/links/3")`. Their path is written as in a URL (`%20` for a
space). What [`describe(..)`](api:zeste::api::Api::describe) says of them in
the document is checked as any other answer. The routes given to
`.actix(..)` need actix-web's runtime: test them with its own
`actix_web::test`.

A test can build a client of its own, on another application or another
state: `Client::new(&app, &t.db)`, `Client::with_state(&app, state)`.

## Typed calls

The client knows the application's resources: a test can name them
rather than write their paths, and read the answer back as the
resource's output.

```rust
// sample/tests/testing.rs
{{#include ../../sample/tests/testing.rs:typed}}
```

- `retrieve::<R>(key)` is `GET /<path>/<key>`, read as `R`'s output: the
  key is the model's (`StationId`) or a raw one (`3`), and **a key of
  another table does not compile**. A prefixed key is written with its
  prefix in the URL.
- `list::<R>()` is a [`Page`](api:zeste::testing::Page): its `results`
  read as outputs, the rest of the answer in `meta`, `count()`, `nav()`;
  `next()` and `prev()` ask for the pages beside it, in the list's mode
  (a page number, an offset, a cursor: [Pagination](pagination.md#in-tests)).
  `.filter(name, value)` is a filter of the resource's filter set; a name
  it does not have fails the test.
- `create::<R>(&body)`, `update::<R>(key, &body)`,
  `partial_update::<R>(key, &body)`, and `destroy::<R>(key)`.
- Each takes `.fields(..)`, `.include(..)`, `.param(..)`, `.as_user(..)`,
  `.unchecked()`. Awaited, it fails the test unless the status is the
  operation's (200, 201 for a creation), and gives the output; `.send()`
  gives the answer, whatever its status.

An output reads back as it went out: by its fields' JSON names, a key
without its prefix. A field not sent is `None`: not asked for (`fields`,
`include`), or a null that `skip_null` leaves out. A file reads back with
what the answer said of it, [`File::described`](api:zeste::db::types::File::described)
(`{url, name, size}`); its key, not sent, is empty. The `Deserialize` this
needs is written by `#[derive(Serializer)]`, for every output; it costs
nothing measurable to build. A row an action answers (`#[derive(Row)]`)
reads back too.

Actions are called by their names:

```rust
// sample/tests/testing.rs
{{#include ../../sample/tests/testing.rs:actions}}
```

- `action::<H>("name")` checks the name when the call is made, and fails
  the test with the actions `H` has.
  [`zeste::action!`](api:zeste::action)`(H, "name")` checks it **when the
  test compiles**, as a rule's names are.
- `.on(key)` gives a detail action its object; `.segment(name, value)` a
  `{segment}` of its path. Then `.request()` (to add parameters, a user),
  `.json(&body)`, or `.send()`.
- `endpoint(f)` is an endpoint's action, by its function.

A [nested form](nested-routes.md) of a resource is called by its name and
its parents' keys: `client.nested(NoteResource::station, station.id)`
gives the same calls under `/stations/{station}/notes`; a tuple of keys
for a form two levels deep ([Nested routes](nested-routes.md#testing)).

## What a test reads besides the answer

**The SQL statements** a request runs, Django's `assertNumQueries`:
zeste's promise of no N+1, checked in your tests.

```rust
// sample/tests/testing.rs
{{#include ../../sample/tests/testing.rs:queries}}
```

[`Queries::assert_count`](api:zeste::testing::Queries::assert_count)
fails the test with the statements. The audit log's entries are not
counted: a server writes them apart.

**The mail sent** (Django's `mail.outbox`): in a test, a mailer that
sends to the console (the default) or to a memory sends to a memory the
test reads, `t.mail()`. A mailer through SMTP or Mailgun is kept: that
is a test of it. `t.mail()` and `t.jobs()` are methods of the plugin
crates' traits (`zeste::mail::MailTest`, `zeste::jobs::JobsTest`), in
scope in a `#[zeste::test]`; a test written without it imports them.

```rust
// sample/tests/mail.rs
{{#include ../../sample/tests/mail.rs:mail}}
```

**Throttling** is off in a test, so that an application's rates do not
refuse the tests' requests; `t.throttle(true)` turns it on
([Throttling](throttling.md#in-tests)).

**The jobs** queued: `t.jobs().run_all().await` runs each run due, one
after the other, in the test (Celery's `ALWAYS_EAGER`, called when the
test wants):

```rust
// sample/tests/jobs.rs
{{#include ../../sample/tests/jobs.rs:jobs}}
    // …
}
```

**The audit log** is written as each call ends, in the test's
transaction, rather than by its task.

**A command** (Django's `call_command`): `t.command(name, args)` runs a
plugin's command on the test's database. `.variable(name, value)` gives it
an environment variable, for it alone; `.answers([..])` answers its
questions in order, as typed on a terminal. It gives the command's error
in words:

```rust
// sample/tests/auth_routes.rs
{{#include ../../sample/tests/auth_routes.rs:commands}}
    // …
}
```

The application's own commands (`Cli::command`, [The command
line](cli.md#the-applications-own-commands)) are the command line's,
which a test does not build: give it, with `.cli(&cli)`, and they are
found first, then the plugins', as `app <command>` finds them. Build the
`Cli` in the library (`pub fn cli() -> zeste::cli::Cli`), its `main` then
`app::cli().main()`, so that the tests reach it:

```rust
// sample/tests/testing.rs
{{#include ../../sample/tests/testing.rs:own_command}}
```

## Each answer held to the OpenAPI document

The client checks each answer against the application's OpenAPI document,
the whole one: the operation the request reached, the status it answered,
the schema the document gives for it. An answer the document does not
describe fails the test, with what differs:

```text
GET /lies answered 200 not as the OpenAPI document says (sample/tests/testing.rs:208:33; `.unchecked()` skips the check):
- "three" is not of type "integer"
the answer: "three"
```

It finds what the compiler cannot see: a hand-written
[`JsonSchema`](api:trait@zeste::JsonSchema) that lies, an `AnyJson` that says
nothing, a status the document forgot. The sample's tests found two in
zeste itself: an action's 404 and a list's (an unknown `format`) were not
in the document.

```rust
// sample/tests/testing.rs
{{#include ../../sample/tests/testing.rs:document}}
```

Not held to the document: a path no route serves, a plugin's route the
document does not describe (`/metrics`), and what any request may be
answered (a 304 to a GET that sent its `ETag`, a 413, a 429, a 5xx).
`.unchecked()` skips the check, on a request or a client.

An action's own refusal (a `409` when what it acts on changed, a `422`)
is held to the document once the action declares it,
`#[action(POST, answers(409, 422 = CompileErrors))]`
([The statuses it refuses with](actions.md#answers)): its test reads it
without `.unchecked()`, as the sample's second `cancel` of a
reservation; one it answers without declaring still fails.

### What a request wrote {#touches}

An action that says [what it writes](actions.md#touches)
(`touches(..)`, be it empty) is held to it too. When the request wrote a
table another resource serves, and `touches` does not name its model, the
test fails:

```text
- it wrote the table `bill`, which `/bills` serves, and its `touches(..)` does not name its model
```

An action without `touches` is not asked anything, and a table no
resource serves is nobody's to show. SQL written by hand is seen once the
code calls [`db.wrote`](api:zeste::db::Db::wrote), and a write a spawned task
makes is not seen.

## Settings and other applications

The application is a function: a test builds the one it needs.
`#[zeste::test(app = …)]` gives it; by default it is `<crate>::app()`, the
crate `[workspace.metadata.zeste] app` names (what `zeste new` writes), or
the test's own package:

```rust
// sample/tests/jobs.rs: a mailer, the jobs
#[zeste::test(seed = "../seed.sql", app = mailing_app())]
```

That is Django's `override_settings`: settings are the code that builds
the application.

## Running the tests

`cargo test` runs them, on `ZESTE_TEST_DATABASE_URL`, read from the
environment or from the project's `.env`.

- **Without it, a test on PostgreSQL fails**, and says what to do: a test
  that cannot run does not pass.
- `ZESTE_TEST_SKIP_DATABASE=1` skips them on purpose: they pass without
  running. Never in the CI.
- The schemas are named `zeste_test_…`: the shared ones by the test
  binary and a hash, those of the tests of their own by the test's name.
  The shared ones of earlier migrations are dropped when another is made.
- The user `ZESTE_TEST_DATABASE_URL` names creates schemas, and the
  extensions the domains declare (or they are there already). Each is
  created in `public` before a schema is migrated
  ([`extensions_in_public`](api:zeste_db::migrations::extensions_in_public)):
  a migration's `CREATE EXTENSION` run in a test's schema would put it
  there, out of the other schemas' sight, and drop it with the schema. A
  fresh server (a CI's) needs nothing done by hand.

In debug builds, the crates that check a PostgreSQL password (SCRAM) are
slow: 80 ms a connection. `zeste new` optimizes them in the dev profile
(`[profile.dev.package.sha2] opt-level = 3`, and the others): 8 ms. It
optimizes `serde_json` and its maps (`indexmap`, `hashbrown`) too: the
OpenAPI document each test builds, to hold the answers to, takes a third
less. A project made before can copy those lines from the workspace's
`Cargo.toml` that `zeste new` writes.

## Reference

`#[zeste::test(..)]`:

| | |
| --- | --- |
| (nothing) | a transaction rolled back, on the binary's shared schema |
| `schema` | a schema of the test's own, migrated (and seeded) for it |
| `app = expr` | the application; by default `<app crate>::app()` |
| `seed = "file.sql"` | run once on the shared schema, or on the test's own |
| `sql = "file.sql"` | run in the test's transaction before it (several) |

The test is an `async fn` taking one argument, the
[`Test`](api:zeste::testing::Test); it may return `Result<(), E>`, and
take `#[should_panic]` or `#[ignore]`.

| Item | What it is |
| --- | --- |
| [`Test`](api:zeste::testing::Test) | `db`, `app`, [`client()`](api:zeste::testing::Test::client), [`user(..)`](api:zeste::testing::Test::user), [`queries(..)`](api:zeste::testing::Test::queries), [`mail()`](api:zeste::testing::Test::mail), [`clear_mail()`](api:zeste::testing::Test::clear_mail), [`jobs()`](api:zeste::testing::Test::jobs), [`sql(..)`](api:zeste::testing::Test::sql), [`command(..)`](api:zeste::testing::Test::command) ([`CommandBuilder`](api:zeste::testing::CommandBuilder)), [`state()`](api:zeste::testing::Test::state), [`throttle(on)`](api:zeste::testing::Test::throttle) ([off unless asked](throttling.md#in-tests)); [`Test::new(app, db)`](api:zeste::testing::Test::new) without the macro |
| [`UserBuilder`](api:zeste::testing::UserBuilder) | [`staff`](api:zeste::testing::UserBuilder::staff), [`superuser`](api:zeste::testing::UserBuilder::superuser), [`groups`](api:zeste::testing::UserBuilder::groups), [`password`](api:zeste::testing::UserBuilder::password), [`email`](api:zeste::testing::UserBuilder::email), [`inactive`](api:zeste::testing::UserBuilder::inactive); a [`User`](api:zeste::testing::User) when awaited |
| [`Client`](api:zeste::testing::Client) | [`new`](api:zeste::testing::Client::new), [`with_state`](api:zeste::testing::Client::with_state), [`as_user`](api:zeste::testing::Client::as_user), [`as_identity`](api:zeste::testing::Client::as_identity), [`anonymous`](api:zeste::testing::Client::anonymous), [`token`](api:zeste::testing::Client::token), [`sign_in`](api:zeste::testing::Client::sign_in), [`sign_in_at`](api:zeste::testing::Client::sign_in_at), [`logout`](api:zeste::testing::Client::logout), [`header`](api:zeste::testing::Client::header), [`unchecked`](api:zeste::testing::Client::unchecked); [`get`](api:zeste::testing::Client::get), [`post`](api:zeste::testing::Client::post), [`put`](api:zeste::testing::Client::put), [`patch`](api:zeste::testing::Client::patch), [`delete`](api:zeste::testing::Client::delete), [`request`](api:zeste::testing::Client::request) |
| typed calls | [`retrieve`](api:zeste::testing::Client::retrieve), [`list`](api:zeste::testing::Client::list), [`create`](api:zeste::testing::Client::create), [`update`](api:zeste::testing::Client::update), [`partial_update`](api:zeste::testing::Client::partial_update), [`destroy`](api:zeste::testing::Client::destroy), [`action`](api:zeste::testing::Client::action), [`endpoint`](api:zeste::testing::Client::endpoint); [`Typed`](api:zeste::testing::Typed), [`TypedList`](api:zeste::testing::TypedList), [`Page`](api:zeste::testing::Page), [`ActionCall`](api:zeste::testing::ActionCall), [`zeste::action!`](api:zeste::action); a form's: [`nested`](api:zeste::testing::Client::nested), [`NestedCalls`](api:zeste::testing::NestedCalls), [`ParentKeys`](api:zeste::testing::ParentKeys) |
| [`RequestBuilder`](api:zeste::testing::RequestBuilder) | [`query`](api:zeste::testing::RequestBuilder::query), [`param`](api:zeste::testing::RequestBuilder::param), [`params`](api:zeste::testing::RequestBuilder::params), [`json`](api:zeste::testing::RequestBuilder::json), [`multipart`](api:zeste::testing::RequestBuilder::multipart) ([`Multipart`](api:zeste::testing::Multipart)), [`body`](api:zeste::testing::RequestBuilder::body), [`header`](api:zeste::testing::RequestBuilder::header), [`token`](api:zeste::testing::RequestBuilder::token), [`as_user`](api:zeste::testing::RequestBuilder::as_user), [`as_identity`](api:zeste::testing::RequestBuilder::as_identity), [`anonymous`](api:zeste::testing::RequestBuilder::anonymous), [`peer`](api:zeste::testing::RequestBuilder::peer), [`unchecked`](api:zeste::testing::RequestBuilder::unchecked), [`send`](api:zeste::testing::RequestBuilder::send) |
| [`Response`](api:zeste::testing::Response) | [`status`](api:zeste::testing::Response::status), [`json`](api:zeste::testing::Response::json), [`json_as`](api:zeste::testing::Response::json_as), [`text`](api:zeste::testing::Response::text), [`bytes`](api:zeste::testing::Response::bytes), [`header`](api:zeste::testing::Response::header), [`headers`](api:zeste::testing::Response::headers), [`assert_status`](api:zeste::testing::Response::assert_status) |
| [`Queries`](api:zeste::testing::Queries) | `value`, `statements`, [`count`](api:zeste::testing::Queries::count), [`assert_count`](api:zeste::testing::Queries::assert_count) |
| [`TestJobs`](api:zeste::testing::TestJobs) | [`run_all`](api:zeste::testing::TestJobs::run_all), [`jobs`](api:zeste::testing::TestJobs::jobs) |
| [`Db::pinned`](api:zeste::prelude::Db::pinned) | a test's connection, in a transaction never committed; [`is_pinned`](api:zeste::prelude::Db::is_pinned) |
| [`Application::dispatcher`](api:zeste::Application::dispatcher) | zeste's routing, in process ([`Dispatcher`](api:zeste::api::dispatch::Dispatcher)) |
| [`check`](api:zeste::testing::check), [`check_database`](api:zeste::testing::check_database), [`fresh_schema`](api:zeste::testing::fresh_schema), [`empty_schema`](api:zeste::testing::empty_schema) | what `zeste check` says, the migrations on a database, a schema by hand |

The compile errors of `#[zeste::test]` are [there](errors.md#tests).
