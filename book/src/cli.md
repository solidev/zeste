# The command line

A Django project has `manage.py`: `makemigrations`, `migrate`,
`runserver`, `check`, and the management commands that apps add. In zeste,
the application's own binary plays that part. Its commands come from
zeste, in the library, and you add your own beside them, as Django's
management commands.

This chapter describes those commands, the [`Application`](api:zeste::Application) value they work
on, how to serve it, and how to test it.

## The application's binary

The `main` of an application is one line. No change of the application
ever has to touch it:

```rust
// app/src/main.rs: the whole file
fn main() -> std::process::ExitCode {
    zeste::cli::main(app::app())
}
```

[`zeste::cli`] comes with the `cli` feature of zeste, which is on by default.

You can run the commands in two ways. With cargo, from the workspace:

```bash
cargo run -p app -- migrate
```

Or with the `zeste` tool ([Starting a project](starting.md)), from any
folder of the project:

```bash
zeste make
zeste check
zeste migrate
zeste openapi --out openapi.json
```

The tool finds the application's package, runs
`cargo run -q -p <app> -- <command>`, and gives it the variables of the
project's `.env` file (a variable already set in your shell wins). Every
command that the tool does not know itself goes to the application in
this way.

The two lists of commands are separate. `zeste --help` lists the tool's
own commands (`new`, `add`, `doctor`, `inspect`). `zeste help-app` lists
the application's: the same list as `cargo run -p app -- help`.

> **Coming from Django:** `manage.py` is a script that loads the
> settings. Here the commands are compiled into your application's
> binary, so they always see the same models and resources as the server.

## The commands zeste gives you

Here are the commands, grouped by what they work on, with their closest
Django equivalent. The [Reference](#reference) has the complete list of
options.

### Migrations

| zeste | Django | Does |
| --- | --- | --- |
| `make` | `makemigrations` | Writes the migrations of what changed in the models. |
| `check` | `check`, `makemigrations --check` | Fails if the application does not hold together: see below. |
| `status` | `showmigrations` | Lists the migrations the database has applied, and those it has not. |
| `migrate` | `migrate` | Applies the migrations the database does not have. |

`check` needs no database: it reads the application as it is compiled.
It fails when the models do not hold together across domains, when they
have changes without a migration, when a folder's index of migrations
(`embedded.rs`) is not what its files are, when the binary is older than
its migrations, when a search (or zeste's feature `trigram`) needs an
extension that no domain declares,
when a resource has an option that no plugin reads, and when a name is
longer than the 63 bytes PostgreSQL keeps ([Limits](limits.md)). It notes
the `ZESTE_…` variables that are set and that nothing reads
([Settings](settings.md)). When all is well:

```text
{{#include ../tutorial-project/out/p1-check.txt:2:}}
```

and a model changed without its migration:

```text
{{#include ../tutorial-project/out/p4-check-unmade.txt:2:3}}
```

`make` asks you, as Django does, when a change looks like a rename ("Was
`catalog_book.name` renamed to `catalog_book.title`?"). `--rename` answers
in advance: `--rename old_table=new_table`, or
`--rename table.old_column=new_column`. `--name` gives the new migrations a
name: each domain that changed gets one of that name.

`migrate --fake` records the migrations as applied without running them,
as Django's `migrate --fake`. `migrate --only a,b` applies the migrations
of the named domains only. Every domain is still put in order, so a
domain's migrations still come after those it depends on.

[Migrations](migrations.md) explains how they are written, stored and
applied.

### The schema and the database

These commands compare the models with a real database. They are most
useful when an application takes over a database that already exists
([Starting from a database](inspect.md)).

- `schema` prints the SQL (DDL) that creates the tables of the models,
  as Django's `sqlmigrate` does for one migration.
- `schema diff` prints a draft of the SQL that would make the database
  match the models. It is a draft to read, not a migration.
- `dbcheck` compares the models with the database: the tables, the
  columns and their types, and the foreign tables and their keys; it
  prepares each [statement written by hand](queries/raw-sql.md#checked)
  the application lists, and compares its parameters and columns with
  its types. It
  reads the values of each column of choices, and says those that are
  not choices, with their number of rows; a value the enum cannot read
  makes it fail:

```text
{{#include ../tutorial-project/out/p6-dbcheck-lost.txt:2:3}}
```

A value kept by the enum (`#[choice(other)]`) is said without failing
("… kept by its type"). An array of choices is read element by
element: each value that is not a choice is counted once per row that
holds it ([A list of choices](models/custom-types.md#a-list-of-choices)). It also says each group slug that a rule names
and that no group of the database has, as a warning
([Permissions](permissions.md)), and each list without pagination whose
table PostgreSQL estimates larger than its `max_rows`, as a warning too
([No pagination](pagination.md#none)). With `--rules FILE`, it compares each
key's `on_delete` with the rules of the old Django application
([Answering as Django did](django.md)). It reads every row of each
typed JSON column (`Json<T>`, not `Json`) as its type, in pages of the
table's key, and says the rows that are not one, grouped by the place of
the mistake and its reason, with some of their keys; such a row makes it
fail:

```text
json_mapping.stats: 4 rows of 5 are not a Stats
  lines: invalid type: string, expected i64   1 rows (keys 2)
  storages[]: invalid type: string, expected i64   2 rows (keys 3, 4)
```

`--sample N` reads the first N rows of each JSON column only. It reads
whole tables: run it by hand, or in a deployment, not at each start.

- `constraints` lists the constraints and indexes that the models and the
  database do not have alike. `--sql` prints the statements that give the
  database the models' names.
- `verify` applies every migration to a new, empty schema, compares the
  result with the models, and drops the schema. With
  `--against URL [--schema S]`, it also compares the result with the
  database the models were written from.

### The API

- `openapi` prints the [OpenAPI](openapi.md) document; `--out FILE`
  writes it to a file; `--domain booking` writes one domain's: its paths,
  and the schemas they use from any domain ([One domain's
  document](openapi.md#one-domain)).
- `routes` lists the routes, by domain, as `show_urls` of
  django-extensions does: the resources', the [views'](views.md), and
  those described by hand. Then the plugins' routes that the document
  does not describe (`/status`, `/metrics`, `/docs`…), apart. Each path
  is written in the form its domain's
  [trailing slash](resources.md#trailing-slashes) says (`/stations/`
  under `TrailingSlash::Always`). Then what the plugins list beside
  them: a site's [pages](pages/routing.md#order), each with its method
  and name.
- `serve` runs the server ([Serving](#serving)), as `runserver` does.
- `help` prints the list of commands, with those of the plugins and of
  the application.

### Drawing the models

`diagram` (zeste's feature `diagram`, on by default: the crate
`zeste-diagram`, whose command the facade gives the application) writes
the source of a diagram of the models: their tables,
their columns, their keys, and the relations between them, those
declared between domains by `zeste::relations!` included. It is what
`graph_models` of django-extensions does. zeste does not draw it: the
source is for a tool of your choice, [D2](https://d2lang.com) (by
default), Mermaid, Graphviz or PlantUML:

```text
{{#include ../queries-project/out/cmd-diagram-mermaid.txt}}
```

An edge goes from the table that holds the key to the table it points
to, and is named by the relation, with its name from the other model in
parentheses: `region (stations)` is `Station::region()`, and
`Region::stations()` back. Its ends say how many rows each side has, as
crow's feet: a key that may be null leads to zero or one row, a unique
key is one-to-one, a many-to-many has many rows at both ends and names
its link table. A relation declared apart is dashed (`..` in Mermaid),
a key that no relation follows (`unfollowed`) too, and named so. A table
outside the domains or tables asked for is drawn without its columns
when a key points to it.

The options choose what is drawn:

- `--format d2|mermaid|dot|plantuml`;
- `--domains network,fleet` or `--tables network_station,fleet_train`
  (by their names in the database): only those;
- `--exclude …`: without some relations, by kind (`fk`, `m2m`,
  `declared`, `unfollowed`), by name (`stations`, either side's), by key
  (`network_station.region_id`) or by link table;
- `--columns all|keys|none`: every column (the default), the keys only,
  or none; `--types` adds the columns' SQL types (Mermaid always has
  them: it needs one);
- `--on-delete` adds each key's rule, `[cascade]`, to its edge;
- `--group` draws the tables of each domain together;
- `--out FILE` writes the source to a file.

```bash
zeste diagram --group --columns keys --out models.d2 && d2 models.d2
zeste diagram --format dot --domains network | dot -Tsvg > network.svg
```

The book's diagrams of the models are drawn this way, by the scripts
that replay its examples, so they are always the code's: the
[sample's](sample.md#its-models), and the
[tutorial's library](tutorial/part2-models.md#what-we-have).

### Which database a command uses

A command that needs a database reads its address from `DATABASE_URL`, or
from `--database URL` when you give it:

```bash
zeste migrate --database postgres://library:library@127.0.0.1:5432/library
```

Commands that use no database (`make`, `check`, `schema`, `openapi`,
`routes`, `diagram`, `messages`) refuse `--database`.

An application whose models live in several databases
(`#[model(database = "stats")]`, see [Databases](databases.md)) runs
`status`, `migrate`, `constraints`, `verify`, `schema diff` and `dbcheck`
on one database at a time. `--to stats` chooses that database's domains,
at `DATABASE_URL_STATS` (or `--database`):

```bash
zeste migrate --to stats
```

The first versions of the commands took the address bare
(`migrate postgres://…`). This is still accepted for a while.

### What the commands print, and logging

The commands write zeste's events to the standard error, through
`tracing`. `RUST_LOG` says what is written (`info` by default;
`RUST_LOG=zeste::sql=debug` adds every SQL statement and its duration).
`ZESTE_LOG=json` writes one JSON object per line, for a log collector. See
[Logging](logging.md).

## The application, described once

Every command works on one value: the `Application` that `app()` returns.

```rust
// sample/src/lib.rs (shortened)
pub fn app() -> zeste::Application {
    zeste::Application::new("The railway", env!("CARGO_PKG_VERSION"))
        .models(network_models::migrations())
        .models(accounts_models::migrations())
        // …
        .api(network_api::api())
        .api(fleet_api::api())
        // …
        .auth(accounts_ops::TokenAuth)
}
```

Each domain gives its parts. A models crate gives its tables and its
migrations (`migrations()`), and an api crate gives its resources, each
named once (`api()`):

```rust
// sample/crates/network/network-api/src/lib.rs (shortened)
pub fn api() -> zeste::api::Api {
    zeste::api::Api::new("network")
        .resource::<stations::StationResource>()
        .resource::<lines::LineResource>()
}
```

The application adds how users sign in (`.auth(…)`, see
[Authentication](authentication.md)) and its plugins (`.with(…)`, see
[Plugins](plugins.md)).

Everything else follows from this one value. What a Django project lists
in `INSTALLED_APPS`, `urls.py` and its settings, zeste reads from it:

| What | From the value |
| --- | --- |
| every table | `app.schema()` |
| every migration | `app.migrations()` |
| the OpenAPI document | `app.openapi()` |
| the state the resources share | `app.state(db)` |
| the routes | `app.router(state)` (axum), `app.configure(cfg)` (actix-web) |

An api crate depends on no web framework, and needs none of zeste's web
features. Only the application chooses axum or actix-web, so the same
domain crates serve on both.

## Routes that are not resources

An endpoint that reads a request and answers JSON without being a
model's (a dashboard, a webhook, a search across models) is a
[view](views.md): `.view::<Dashboard>()` or `.endpoint(departed)`, on a
domain's [`Api`](api:zeste::api::Api) or on the `Application`. It has
everything a resource's action has: the user, the rules, typed
parameters and bodies, the hooks, the OpenAPI document, the checks.
Write one first.

What is not JSON in and out is a route of the web framework itself, the
escape hatch: static files, a WebSocket, server-sent events, a file
streamed from the storage, a redirect. `Application` never stands in the
way of these. A domain adds them beside its resources:

```rust
// a domain's api crate (fragment)
pub fn api() -> zeste::api::Api {
    zeste::api::Api::new("live")
        .resource::<boards::BoardResource>()
        .axum(|| axum::Router::new().route("/live/departures", get(departures_events)))
}
```

The function given to `.axum(..)` returns an `axum::Router<AppState>`,
so a handler can read the application's state. For actix-web, `.actix(..)`
takes a function that adds services to a `ServiceConfig`. A route that
belongs to no domain goes on the application itself, with the same
`.axum(..)` and `.actix(..)`. A plugin writes its routes once for both
frameworks, as a [`Route`](api:zeste::api::Route) ([Plugins](plugins.md)).

Such a handler asks for the client's address with
[`ClientAddress`](api:zeste::api::ClientAddress), in axum and in actix-web: the
peer's, or the one a [trusted proxy](throttling.md#trusted-proxies) forwards.

```rust
async fn who(ClientAddress(address): ClientAddress) -> String {
    address.map_or("unknown".to_owned(), |ip| ip.to_string())
}
```

The tests' client [serves the routes of `.axum(..)`](testing.md).

`.axum` and `.actix` exist only with zeste's feature of the same name. So
only the crate that uses them depends on the web framework.

What the application gives is ordinary, so you can combine it with
anything else. `app.router(state)` is an ordinary `axum::Router`, and
`app.routes()` is the same router before it is given its state.
`app.configure` is an ordinary actix-web configuration. You can merge,
nest and wrap them with layers like any other.

zeste knows nothing of these routes: they have none of what zeste checks
(no rules, no typed body, no hooks), `zeste check` does not see them
when it looks for a path taken twice, and they are not in the OpenAPI
document by themselves. `.describe(..)`, on an [`Api`](api:zeste::api::Api)
or on the `Application`, adds them:

```rust
.describe(|document| document.path("/live/departures", "get", json!({…})))
```

## The application's own commands

These are Django's management commands. You give each one a name, a line
of help and an async function:

```rust
// app/src/main.rs
fn main() -> std::process::ExitCode {
    zeste::cli::Cli::new(app::app())
        .command("import-stations", "loads stations from a CSV file", import_stations)
        .main()
}

async fn import_stations(cmd: zeste::api::CommandInput) -> zeste::cli::Result {
    let db = cmd.db()?;
    let [path] = cmd.args.as_slice() else {
        return Err("usage: import-stations FILE".into());
    };
    // …
}
```

The function is given a [`CommandInput`](api:zeste::api::CommandInput), as a plugin's command is:
`cmd.app`, the application; `cmd.args`, the arguments that follow the
command's name, unparsed; and `cmd.db()`, the database the command line
names (`--database URL`, `DATABASE_URL`, or `--to stats` for
`DATABASE_URL_STATS`), connected when the command asks for it. A command
that never asks needs no database. `?` turns most errors into the
command's; an error it returns is printed, and the command exits with a
failure. A command's error is `Send + Sync`, as a plugin's is, so `?`
converts the error of `cmd.db()` too.

The command is listed by `help`, and runs like the others:

```bash
zeste import-stations stations.csv
```

A test runs it with `t.command("import-stations", ["stations.csv"])
.cli(&app::cli())`: build the command line in the library, where the
tests reach it ([Testing](testing.md#what-a-test-reads-besides-the-answer)).

When a command of yours has the name of one of zeste's, yours runs.

[Plugins](plugins.md) add commands too: `cache-clear`, `audit-prune`,
`storage-init`, `storage-orphans`, `mail-prune`, `auth-clean`, and the `jobs-…` commands
of [Jobs](jobs.md). A plugin's command is given the application and its
database (`--database`, or `DATABASE_URL`).

## Serving

`serve` reads `DATABASE_URL` and `BIND` (`127.0.0.1:8080` by default; or
`--bind ADDR`), and `DATABASE_REPLICA_URLS` (the replicas the reads go
to, comma-separated: [Databases](databases.md)), connects to the database, and serves every route of the
application with its [CORS](cors.md). It serves on the framework the
application is built with, and on actix-web when it is built with both.

zeste's server is enough for a simple application, and for the first weeks
of a larger one. When you need more (other middleware, several
listeners, a shutdown that waits for the requests in progress), give the
command a server of your own. The command, its options and its place in
the list stay zeste's:

```rust
// app/src/main.rs (fragment)
fn main() -> std::process::ExitCode {
    zeste::cli::Cli::new(app::app()).serve(serve).main()
}

async fn serve(app: &zeste::Application, settings: zeste::cli::Serve) -> std::io::Result<()> {
    let router = app
        .router(app.state_with(settings.databases))
        .layer(TraceLayer::new_for_http());
    // With the client's address: the requests, the limits of signing in
    // and the audit log read it.
    let service = router.into_make_service_with_connect_info::<std::net::SocketAddr>();
    axum::serve(TcpListener::bind(&settings.bind).await?, service)
        .with_graceful_shutdown(signal())
        .await
}
```

`settings` holds the connected database (`db`, the primary), the
databases the requests are served with (`databases`: the primary and its
replicas), the address to listen on (`bind`) and the database's address
as it was given (`database_url`).

**What `serve` says of the database.** Before your server runs, `serve`
says a database that does not answer and a migration changed after it
was applied. The migrations not applied are said by zeste's server,
[`serve_default`](api:zeste::cli::serve_default), as it starts. So a
server that applies them first and then calls zeste's says nothing of
them:

```rust
async fn serve(app: &zeste::Application, serve: zeste::cli::Serve) -> std::io::Result<()> {
    zeste::migrations::migrate(&serve.db, app.migrations(), false)
        .await
        .map_err(|e| std::io::Error::other(format!("the migrations: {e}")))?;
    zeste::cli::serve_default(app, serve).await
}
```

A server of your own that does not call `serve_default` can say them
with [`zeste::cli::database_problems`](api:zeste::cli::database_problems).

`zeste new --serve own` starts the project with this form, in
`app/src/serve.rs`. With axum, `app.router(..)` already has the CORS
layer. With actix-web, CORS is a middleware of the `App`, so your server
wraps it itself:

```rust
// app/src/serve.rs, as `zeste new --web actix --serve own` writes it (fragment)
App::new()
    .wrap(app.actix_cors())
    .app_data(web::Data::new(state.clone()))
    .configure(move |cfg| app.configure(cfg))
```

### Going further: the client's address

zeste's axum server gives each request the client's address
(`into_make_service_with_connect_info::<SocketAddr>()`), which hooks such
as the [audit log](audit.md) read. A server of your own on axum should do
the same if it uses them.

## The tests

The project that `zeste new` writes has three tests, in
`app/tests/schema.rs`:

```rust
// app/tests/schema.rs
{{#include ../tutorial-project/library/app/tests/schema.rs}}
```

`check` runs, in `cargo test`, what `zeste check` checks, and fails with
the same messages. `check_database` applies every migration to an empty
schema of `ZESTE_TEST_DATABASE_URL`, and compares the schema they built
with the models, table by table. `zeste::testing::problems(&app)` gives
what `check` reports as a list, for a test that wants to look at it.

The third is a `#[zeste::test]`: a test given the application, a database
(a transaction rolled back at its end, by default) and a client. Its
page is [Testing an application](testing.md).

`ZESTE_TEST_DATABASE_URL` is read from the environment, or from the
project's `.env`. Without it, a test on PostgreSQL **fails**, with a
message that says how to give a database:

```text
{{#include ../tutorial-project/out/p6-test-nodb.txt:22:24}}
```

`ZESTE_TEST_SKIP_DATABASE=1` skips those tests on purpose: they pass
without running.

A test can also make a schema by hand:
[`zeste::testing::fresh_schema(&app, name)`](api:zeste::testing::fresh_schema)
creates a schema (dropped first if it is there) with the application's
migrations applied, and gives its `Db`, or `None` when the tests are
skipped on purpose; `zeste::testing::empty_schema(name)` does the same
without the migrations.

## Reference

### Commands

| Command | Does |
| --- | --- |
| `make [--name N] [--rename OLD=NEW]…` | Writes the migrations of what changed in the models. `--rename old_table=new_table` or `table.old_column=new_column`; otherwise asked. |
| `check` | Fails if the models do not hold together across domains, have changes without a migration, if a folder's index (`embedded.rs`) is not what its files are, if the binary is older than its migrations, if a search (or the feature `trigram` or `vector`) needs an extension no domain declares, if a resource has an option no plugin reads, if a cursor resource orders by a value it cannot follow, or if a name is longer than 63 bytes. Notes the variables nothing reads; warns of a cursor whose default ordering no index serves ([Pagination](pagination.md#index)). |
| `status` | What the database has applied, and has not. |
| `migrate [--fake] [--only a,b]` | Applies what the database has not. `--fake`: only records it. `--only`: these domains only. |
| `constraints [--sql]` | The constraints and indexes that the models and the database do not have alike. `--sql`: the statements that rename them. |
| `verify [--against URL [--schema S]]` | Applies every migration to an empty schema, compares the result with the models (and with the database at URL: [Starting from a database](inspect.md)), drops the schema. `--schema` is `public` by default. |
| `schema` | The DDL of the models. |
| `schema diff` | A draft of what would make the database match the models. |
| `dbcheck [--rules FILE] [--sample N]` | Compares the models with the database: tables, columns, types; the foreign tables and their keys; the values of the columns of choices that are not choices; the rows of typed JSON columns that are not their type (`--sample N`: the first N rows of each); the group slugs no group has; a list without pagination whose table PostgreSQL estimates larger than its `max_rows` (a warning); with `--rules FILE`, each key's `on_delete` with the old application's rules. |
| `dumpdata [TABLE...] [--output FILE]` | The rows of the tables named (a table, or Django's `app.model`), of every table without one, as fixtures: Django's JSON ([Fixtures](migrations.md#fixtures)). |
| `loaddata FILE...` | Fixtures written into the tables, every file in one transaction: a row already there updated, the identities set past the keys. |
| `openapi [--domain NAME] [--out FILE]` | The [OpenAPI](openapi.md) document; one domain's with `--domain`. |
| `routes` | The routes, by domain. |
| `messages [-p CRATE]…` | The texts of `tr!(..)` and `#[msg(..)]` gathered into each crate's `locale/<code>.po` (Django's `makemessages`): every crate with a `locale/` folder, or the crates named (zeste's feature `translate`: [Translations](translations.md#messages)). |
| `diagram [--format F] [--domains a,b] [--tables t,u] [--exclude r,s] [--columns all\|keys\|none] [--types] [--on-delete] [--group] [--out FILE]` | The source of a diagram of the models and their relations, in D2, Mermaid, Graphviz (`dot`) or PlantUML ([Drawing the models](#drawing-the-models)); [`zeste::diagram`] in code. |
| `serve [--bind ADDR]` | The server, on the framework the application is built with. |
| `help` | The list, with the plugins' commands and the application's own. |

Every command that uses a database takes `--database URL`. `status`,
`migrate`, `constraints`, `verify`, `schema diff` and `dbcheck` take
`--to NAME`: the domains of the database `NAME`, at
`DATABASE_URL_<NAME>`.

### Environment variables

| Variable | Read by |
| --- | --- |
| `DATABASE_URL` | Every command that uses a database. |
| `BIND` | `serve`: the address to listen on. `127.0.0.1:8080` by default. |
| `RUST_LOG`, `ZESTE_LOG` | What is logged, and how ([Logging](logging.md)). |
| `DATABASE_URL_<NAME>` | The commands given `--to name`. |
| `ZESTE_TEST_DATABASE_URL` | [`zeste::testing`]: the database of the tests, also read from `.env`. |
| `ZESTE_TEST_SKIP_DATABASE` | `zeste::testing`: `1` skips the tests on PostgreSQL on purpose. |

[Settings](settings.md) lists every variable, with those of the plugins.

### `zeste::cli`

| Item | Is |
| --- | --- |
| [`zeste::cli::main(app)`](api:zeste::cli::main) | The command line with zeste's commands only. |
| [`Cli::new(app)`](api:zeste::cli::Cli::new) | A command line, to add to. |
| [`.command(name, about, f)`](api:zeste::cli::Cli::command) | A command of the application's own; `f` is `async fn(CommandInput) -> zeste::cli::Result` (`cmd.app`, `cmd.args`, `cmd.db()?`). |
| [`.serve(f)`](api:zeste::cli::Cli::serve) | What `serve` runs; `f` is `async fn(&Application, zeste::cli::Serve) -> std::io::Result<()>`. |
| [`.main()`](api:zeste::cli::Cli::main) | Runs the command of the process's arguments. |
| [`zeste::cli::Serve`] | What a server is given: `db`, `bind`, `database_url`. |

### `Application`

| Method | Does |
| --- | --- |
| [`Application::new(title, version)`](api:zeste::Application::new) | The application, with its title and version (for OpenAPI and `help`). |
| [`.models(domain)`](api:zeste::Application::models) | A domain's tables and migrations: `<domain>_models::migrations()`. |
| [`.api(api)`](api:zeste::Application::api) | A domain's resources: `<domain>_api::api()`. |
| [`.auth(authenticator)`](api:zeste::Application::auth) | How users sign in ([Authentication](authentication.md)). |
| [`.with(plugin)`](api:zeste::Application::with) | A [plugin](plugins.md). |
| [`.axum(..)`](api:zeste::Application::axum), [`.actix(..)`](api:zeste::Application::actix) | Routes that belong to no domain. |
| [`.describe(..)`](api:zeste::Application::describe) | Adds paths to the OpenAPI document. |
| [`.trailing_slash(..)`](api:zeste::Application::trailing_slash) | Whether the paths end with a `/` ([Trailing slashes](resources.md#trailing-slashes)). |
| [`.schema()`](api:zeste::Application::schema), [`.migrations()`](api:zeste::Application::migrations), [`.openapi()`](api:zeste::Application::openapi) | What the commands read. |
| [`.state(db)`](api:zeste::Application::state) | The state the resources share. |
| [`.router(state)`](api:zeste::Application::router), [`.routes()`](api:zeste::Application::routes) | The routes, for axum. |
| [`.configure(cfg)`](api:zeste::Application::configure), [`.actix_cors()`](api:zeste::Application::actix_cors) | The routes and the CORS middleware, for actix-web. |
