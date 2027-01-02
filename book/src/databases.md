# Databases: primary and replicas

This chapter covers two needs. The first is to spread the reads of a
busy application over *replicas*: read-only copies of the database that
PostgreSQL keeps up to date. The second is to keep some tables in another
database.

In Django, both go through the `DATABASES` setting and a *database
router*, a class whose `db_for_read` and `db_for_write` methods choose a
database for each query. zeste has no router class. Instead:

- each database is a [`Cluster`](api:zeste::db::Cluster): one *primary*, the server that is
  written, and its replicas;
- a request that only reads goes to a replica, and a request that writes
  goes to the primary, automatically;
- a model says which database its table is in, with
  `#[model(database = "…")]`.

## Reading on replicas

You build a `Cluster` from the primary, add its replicas, and give it to
the application's state:

```rust
use zeste::api::Databases;
use zeste::prelude::*;

let primary = Db::connect(&std::env::var("DATABASE_URL")?)?;
let replica = Db::connect(&std::env::var("REPLICA_URL")?)?;

let cluster = Cluster::new(primary).replica(replica);
let state = app.state_with(Databases::of(cluster));
```

`app.state_with(..)` is the state your web server is given (see
[The command line](cli.md) for a server of your own, with
[`zeste::cli::Cli::serve`]).

**zeste's own server reads its replicas from the environment**:
`DATABASE_REPLICA_URLS`, comma-separated, beside `DATABASE_URL` (the
primary):

```sh
DATABASE_URL=postgres://app@db-primary/railway \
DATABASE_REPLICA_URLS=postgres://app@db-r1/railway,postgres://app@db-r2/railway \
cargo run -p app -- serve
```

A server of your own is given them too: `serve.databases` is the
`Databases` of the primary and its replicas, `app.state_with(serve.databases)`.
The application's other databases (`Databases::with`) are yours to
build.

From then on, each request picks its server by itself:

- **A request that only reads** (a `GET`) works on a replica. With several
  replicas, the requests take turns.
- **A request that writes** (anything but a `GET`) works on the primary.
- **A replica refuses a write** before it reaches the server: the query
  fails with a `ReadOnly` error. A bug cannot write to a replica by
  mistake.

## Reading your own writes {#reading-after-writing}

A replica is always a little late: the primary sends it its changes, and
applying them takes a moment. Most reads do not care. But a client that
creates an object and then reads the list right after must find the new
object in it.

zeste handles this with a *position*: how far the primary's log has got
(PostgreSQL's LSN, written like `16/B374D848`).

1. Every answer to a write carries the position the primary reached, in
   the header `X-Db-Position`.
2. The client sends this header back with the requests that follow.
3. A read that comes with a position goes to a replica only if that
   replica has caught up with it. Otherwise it goes to the primary.

```text
POST /stations
```

```text
201 Created
X-Db-Position: 16/B374D848
```

```text
GET /stations
X-Db-Position: 16/B374D848
```

A client that sends nothing back is covered too, in part: the server
remembers, per process, the position of each signed-in user's last write,
and sends that user's reads to the primary until a replica has caught up.
This memory is not shared between processes. Behind a load balancer, the
next request may reach another process, so a client that must read its
own writes should send the header back.

The header is only sent when the database has replicas: without them,
nothing can be late. zeste's [CORS](cors.md) lets a browser read it.

### A read that must not be late

Sometimes a piece of code that runs in a reading request must see the
latest data, for example to check a value just before it answers. It asks
for the primary:

```rust
let db = ctx.primary()?;
```

`ctx.primary()` gives the primary of the default database, whatever the
request does.

## Several databases {#several-databases}

A model says which database its table is in. Without it, the table is in
the database named `default`:

```rust
#[derive(Model)]
#[model(table = "visits", database = "stats")]
pub struct Visit { … }
```

The application gives each database a name, and a `Cluster`:

```rust
let databases = Databases::new(db).with("stats", Cluster::new(stats).read_only());
let state = app.state_with(databases);
```

`Databases::new(db)` is the default database on a single server;
`Databases::of(cluster)` is the same with replicas. `.with(name, cluster)`
adds another database. `.read_only()` says that the application never
writes this one: even its primary refuses writes.

In a handler, `ctx.db` is the default database. You ask for another one
by its name:

```rust
let stats = ctx.database("stats").await?;
let visits = stats.all(&Query::<Visit>::new()).await?;
```

The database you get follows the same rule as the request: its primary
for a request that writes, a replica otherwise.

A query on a model sent to another database than its own is refused
before any SQL is sent: a `WrongDatabase` error. Asking for a database the
application does not have is an error too.

The databases are given by code, when the application starts: `zeste
check` cannot know them. A model that names a database nobody gave is
said when the state is built, in the log at `error`, with its tables. On
a model of the book's own with `database = "stats"`, and an application
given only its default database:

```rust
{{#include ../queries-project/src/models.rs:missing}}
```

```text
{{#include ../queries-project/out/databases-missing.txt}}
```

A domain whose models are in two databases is refused by `zeste check`.

`zeste inspect` writes the models of such a database from its tables
([Another database](inspect.md#another-database)).

> **Coming from Django:** there is no `.using("stats")` on a query. The
> model knows its database, so the query cannot go to the wrong one; you
> choose only the [`Db`](api:zeste::db::Db) you run it on.

## What `serve` says of its database

Before it listens, `zeste serve` asks its database whether it answers and
whether its migrations are applied, and says what is wrong in the log and
on the standard error. It starts all the same:

```text
{{#include ../tutorial-project/out/x-serve-no-database.txt:3}}
```

A pool without a free connection, and a statement that never ends, are
in [Limits](limits.md).

## What is not covered {#limits}

- **A transaction covers one database.** A transaction on the default
  database does not include the writes made with `ctx.database("stats")`.
- **A relation does not cross databases.** A foreign key, a nested field
  or a filter cannot join a table of another database.
- **Raw SQL is not checked.** A query written as SQL text is not checked
  for its database, nor for being a write sent to a read-only server
  (PostgreSQL itself refuses a write on a replica).
- **The position is the default database's.** It says how far the
  default primary's log has got, and means nothing to the replicas of
  another database: a read of another database goes to one of its
  replicas without waiting. Do not count on reading your own writes
  there: ask for that database in a request that writes, or give it no
  replicas.
- **Migrations go one database at a time.** A domain's models are all in
  one database (`zeste check` refuses a domain that mixes two). `zeste
  migrate` applies the domains of the default database; `zeste migrate
  --to stats` applies those of `stats`, to `DATABASE_URL_STATS` or the
  `--database` given, as Django's `migrate --database=stats`. A database
  zeste must not change (another application's) is simply never given to
  `--to`. `status`, `constraints`, `verify`, `schema diff` and `dbcheck`
  take `--to` the same way.

## Reference

### Building the databases

| Function | What it is |
| --- | --- |
| [`Cluster::new(db)`](api:zeste::db::Cluster::new) | a database on one server: its primary |
| [`cluster.replica(db)`](api:zeste::db::Cluster::replica) | a replica, read by the requests that do not write |
| [`cluster.read_only()`](api:zeste::db::Cluster::read_only) | a database the application never writes: its primary refuses writes |
| [`cluster.named("stats")`](api:zeste::db::Cluster::named) | the name the cluster's [`Db`](api:zeste::db::Db)s carry, which the models of that database say |
| [`Databases::new(db)`](api:zeste::api::Databases::new) | the default database, on one server |
| [`Databases::of(cluster)`](api:zeste::api::Databases::of) | the default database, with replicas |
| [`databases.with("stats", cluster)`](api:zeste::api::Databases::with) | another database |
| [`databases.missing(&tables)`](api:zeste::api::Databases::missing) | the databases models name and nobody gave, as messages (logged when the state is built) |
| [`app.state_with(databases)`](api:zeste::Application::state_with) | the state of an application on these databases |

### In a request

| | What it is |
| --- | --- |
| [`ctx.db`](api:zeste::api::Ctx::db) | the default database: its primary for a request that writes, a replica otherwise |
| [`ctx.database("stats").await?`](api:zeste::api::Ctx::database) | another database, by the same rule |
| [`ctx.primary()?`](api:zeste::api::Ctx::primary) | the default database's primary, whatever the request |
| the `X-Db-Position` header | the position a client sends back, so that its next read sees its writes ([Reading your own writes](#reading-after-writing)) |

### Errors and variables

| | When |
| --- | --- |
| [`Error::ReadOnly`](api:zeste::db::Error::ReadOnly) | a write sent to a replica, or to a read-only database |
| [`Error::WrongDatabase`](api:zeste::db::Error::WrongDatabase) | a model sent to another database than its own |
| `DATABASE_URL_<NAME>` | the address the commands use with `--to name` ([The command line](cli.md)) |
