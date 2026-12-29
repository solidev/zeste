# What zeste checks, and when

zeste's promise is that a mistake in your code is found before
production. An application that builds, and whose checks pass, fails in
production only for what the data decides: a value already taken, a row
that is not there, what a client sends. This page says where each kind of
mistake is found, what your part is, and what is left for run time.

Django finds most mistakes when the code runs: a misspelt field in a
queryset is a `FieldError` at the first request that builds it, a missing
migration is an error of the database. Its system checks
(`manage.py check`) find some of them earlier. zeste moves as much as it
can to the build, and the rest to its checks.

## Three moments

A mistake is found at one of three moments:

| Level | When | Who sees it |
| --- | --- | --- |
| **compile time** | `cargo build`, and every `zeste` command, which builds first | you, at the line |
| **check time** | `zeste check`, the tests `zeste new` writes, `zeste verify` | you or the CI, before a deployment |
| **run time** | a request, a job | a user, or a line of the log |

```d2 title="The three moments: the first two are the contract, yours to run"
direction: down
contract: "The contract: yours to run, before a deployment" {
  direction: right
  compile: "Compile time" {
    what: |md
      cargo build, and every zeste command

      - a name in a derive's attribute
      - a query's types: columns, rows, keys
      - a relation between domains, where it is declared
    |
  }
  check: "Check time" {
    what: |md
      zeste check, the tests, zeste verify

      - a model changed without its migration
      - two domains that point to each other
      - a key between domains no relation follows
      - an option no plugin reads
    |
  }
  compile -> check: it builds
}
run: "Run time" {
  direction: right
  what: |md
    a request, a job

    - a value already taken, a row not there
    - what a client sends
    - SQL written by hand
  |
  answer: "an error: 400, 404, 409\nnever a crash" {shape: page}
  what -> answer
}
contract -> run: it is deployed
```

**At compile time**, the derives check what is written in their
attributes, and the types check the queries. A field name that the
output does not have in `hide(..)`, an action name in a rule, a count read
as an `i32`, a column of choices compared with a string: each is a
compile error, with a sentence that says what is wrong, at the attribute.
A key is typed by its table, so a wagon's key given for a station's does
not compile either ([Primary keys](models/primary-keys.md#typed-keys)).
A resource that creates writes every column a creation needs, through
its input, a behaviour (one that says it writes it, its `WRITES`) or its
hooks (`hooks_write(..)`), or it does not compile ([Required
columns](inputs.md#required-columns)); an input generated from the model
does not offer what a behaviour writes. A list without pagination says
the most rows it answers (`max_rows`), or it does not compile
([No pagination](pagination.md#none)).
Permission levels that go round, and a table of grants without the
columns it needs, do not compile ([Per object](permissions-objects.md)).
A translated text (`tr!`) whose values, plural forms or id do not match
its catalogues does not compile; a translation missing shows the
master's text and is a `zeste check` warning (an error under
`translations = "strict"`: [Translations](translations.md#checks)).
The rows a query reads have their columns' types, tuples or
[rows of your own](queries/rows.md); a relation between domains is
checked where it is declared; and an action whose answer or body the
OpenAPI document cannot describe does not build
([Actions](actions.md#what-it-answers)). [Compile errors](errors.md)
lists them.

**At check time**, zeste looks at the application as a whole, which no
derive can see alone: a model changed without its migration, two domains
that point to each other, a key between domains that no relation listed
in `app()` follows, a key typed with another table's name than the
one it points to, a search (or the feature `trigram` or `vector`) that needs an
extension no domain declares, an option no plugin reads, a path served twice, an operation
added to the OpenAPI document that does not say who may call it, an
ordering a cursor cannot follow, a list the application leaves without
pagination that does not say its `max_rows`; and it warns of a cursor
that no index serves ([Pagination](pagination.md#index)). `zeste check`
needs no database. The
tests that `zeste new` writes run the same checks, and one more that
needs a database (below).

**At run time** is what only the data can decide. It is answered as an
error (a `400`, a `404`, a `409`), never a crash.

## Your part

The checks are yours to run. zeste does not run them in your place: a
server starts even when a check would fail, so that a deployment you
decided is not refused by a tool. Your part is short:

1. **`cargo build`**. Every `zeste` command builds first.
2. **`zeste check`**:

   ```text
   Every model has its migration.
   ```

3. **`cargo test`, with a database.** The project that `zeste new` writes
   has two tests in `app/tests/schema.rs`:

```rust
// app/tests/schema.rs
{{#include ../tutorial-project/library/app/tests/schema.rs}}
```

   `check` is `zeste check`. `check_database` applies every migration to
   an empty schema of `ZESTE_TEST_DATABASE_URL`, and compares what they
   built with what the models describe: a migration edited by hand that
   does not do what the models say is found here.
4. **`zeste verify`**, when the project has migrations with SQL written by
   hand: it applies every migration to an empty schema, and drops it.

Under this contract, an error in production comes from the data, or it
is a bug of zeste.

### A test that cannot run fails

`cargo test` reads `ZESTE_TEST_DATABASE_URL` from the environment, or from
the project's `.env` (it reads nothing else from it). Without it, a test
that needs PostgreSQL **fails**, and says what to do:

```text
{{#include ../tutorial-project/out/p6-test-nodb.txt:21:23}}
```

A test that was skipped never looks as if it passed. To skip the tests on
PostgreSQL on purpose, where you know there is no database, set
`ZESTE_TEST_SKIP_DATABASE=1`: they then pass without running.

## What `serve` says before it listens

`zeste serve` asks its database a question before it listens: is it
there, and are its migrations applied? It says what is wrong, in its log
and on the standard error, and starts all the same, since a database may
come back and the migrations be applied by another process:

```text
{{#include ../tutorial-project/out/x-serve-no-database.txt:3:4}}
```

```text
{{#include ../tutorial-project/out/x-serve-unmigrated.txt:3:4}}
```

A migration changed after it was applied is said the same way ("the
database is not what their files say").

## What is left for run time

These are found when the code runs, by nature:

- **What the database decides**: a unique value already taken, a key that
  points nowhere, a check refused. They are answered as errors.
- **What a client sends**: a field name in `?fields=`, the value of a
  filter, a body. They are answered with a `400` that says what is wrong.
- **SQL written by hand**: `query_sql`, `execute_sql`, a template
  (`wrap`), the SQL of a `db_default`, a `sql = "…"` type, an `#[index(sql)]`
  or a `#[check(sql)]`. The migrations apply the last ones, so `zeste
  verify` checks them. The others are the escape hatches, and their names
  say that they are not checked (`raw`, `unchecked`, `query_sql`).
- **Group slugs**, which are rows of a table. `zeste dbcheck`, which has the
  database, says each slug a rule names that no group has.
- **How long a list without pagination is**, which the data decides. Beyond
  its `max_rows` it is a `400` that asks to filter, and a warning in the
  log; `zeste dbcheck` warns of a table PostgreSQL estimates larger than
  it ([No pagination](pagination.md#none)).
- **What is outside**: a mail server, a storage, the network. They are
  answered as errors, and the [health](health.md) checks report them.
- **Data that did not come through your API**, such as a value of a
  column of choices that the enum does not know, or a JSON column's row
  that is not its type (`Json<T>`: a request reading that row is a
  `500` whose log says the type and serde's path to the mistake).
  `zeste dbcheck` finds both: see the end of the [tutorial](tutorial/part6-actions-tests.md#what-the-checks-promise).

## A panic is an answer

zeste's own code does not panic on a request. If something does panic
anyway (your code, a library, or a bug of zeste), the request is answered a
`500`:

```json
{"detail": "Internal server error."}
```

The panic's message is logged as any other error of the server, the
hooks around the resource (a metric, a cache) see a `500` as they see any
other, and the next request is answered as usual. Without this, the web
frameworks close the connection of a request whose handler panics, and
the client sees an incomplete answer, with nothing in the log.

A panic is caught around the resource, around the whole call (for a panic
in a hook), around the routes a plugin adds, and around the routes an
application adds with its framework's own types (`Api::axum(..)`,
`Api::actix(..)`: an axum middleware; with actix-web, a scope of no
prefix mounted after every other route, whose middleware answers the
`500`). Code of your own that
builds an answer can be guarded the same way, with
`zeste::api::call::guarded("doing what", future)`, which turns a panic of
the future into that `500`.

Not covered: a router or an `App` you build around zeste's (a layer of
your own, `App::new().route(..)` beside `app.configure(..)`): they are
the framework's, and keep its behaviour.

> **Coming from Django:** Django answers an exception with a `500` and
> logs it; zeste does the same for a panic. The difference is upstream:
> what Django finds at that point, zeste tries to find at the build or in
> the checks.

## Going further

- [Compile errors](errors.md): the messages of the compile-time checks.
- [Settings](settings.md): the environment variables, and what happens
  when one is wrong.
- [Limits](limits.md): what zeste does with a list of 70,000 keys, a pool
  without a free connection, a body too large.
- [The command line](cli.md): `check`, `verify`, `dbcheck`.
