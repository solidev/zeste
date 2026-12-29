# The railway, a sample application

zeste's repository has a sample application in `sample/`: a railway. It
is small, but it is cut and written as a real application is, and most
examples of this book come from it. It is also where zeste itself is
tested on PostgreSQL.

The railway has stations in regions, lines, trains made of wagons,
drivers, journeys that stop at stations, passengers, goods, and the
reservations of both on the journeys. This chapter shows how it was
started, how to run it, what it serves, and what its tests cover.

## How it was started

Its skeleton is what the `zeste` tool writes ([Starting a
project](starting.md)): a workspace, an application crate, and one crate
per domain and layer. These commands write the same skeleton:

```bash
zeste new railway --web actix --domain network
cd railway
zeste add layer network shared                  # what other domains show of a station, its manager
zeste add domain accounts --layers models,ops   # users, groups, signing in
zeste add domain fleet
zeste add domain timetable
zeste add domain booking --layers models,ops,api
```

The domains are added in the order in which they point to each other: a
journey (in `timetable`) points to stations (in `network`) and to trains
(in `fleet`), so `timetable` comes after both. [Organising an
application](crates.md) explains this order.

Then each model is added one at a time, with a resource for each model
that is served:

```bash
zeste add model network Station code:String name:String city:String
zeste add resource network Station --rule anyone
zeste make
```

Everything else is written by hand, in the files that those commands
wrote: the lengths, keys and indexes of the models, the fields of the
serializers, the rules, the actions. `app()` puts the domains together,
and signs users in with the accounts' token
(`.auth(accounts_ops::TokenAuth)`).

In this repository the application crate is `sample/` (not `app/`), and
the domains are in `sample/crates/`. The repository's workspace says so
to the tool, in its `Cargo.toml`:

```toml
[workspace.metadata.zeste]
app = "sample"
crates = "sample/crates"
```

So `zeste check`, `zeste migrate` and `zeste serve` work from the
repository, as they do in a new project.

## Its models

Here are its models, by domain, with their keys: drawn by
`zeste diagram --group --columns keys` ([Drawing the
models](cli.md#drawing-the-models)), when the book's examples are
replayed. Each edge goes from the key to the table it points to, named
by its relation and, in parentheses, by the relation back. The dashed
one, a station's manager, is the relation declared apart, in
`network-shared`: `network` comes before `accounts`, so its model cannot
name the user's ([Organising an application](crates.md)).

```d2 title="The railway's models by domain, their keys and relations (zeste diagram)"
{{#include ../queries-project/out/sample-models.d2}}
```

## Running it

The repository's `docker-compose.yml` starts a PostgreSQL with PostGIS
(the stations have positions), on port 54329. It also starts the servers
that some plugins' tests use: Redis, an S3 server and Mailpit. Their data
is kept in memory.

```bash
docker compose up -d
export DATABASE_URL=postgres://zeste:zeste@127.0.0.1:54329/zeste_sample
```

There is no `.env` file in the repository, which is why you export
`DATABASE_URL` yourself.

Create the tables with the application's migrations, load a few rows, and
serve:

```bash
zeste migrate                                          # or: cargo run -p sample -- migrate
psql $DATABASE_URL -f sample/seed.sql
zeste serve                                            # on actix-web
```

The search of the stations and trains ignores accents, with PostgreSQL's
`unaccent` extension. The domains that search declare it
(`.extension("unaccent")`), and a migration of `network-models` creates
it.

The sample is built with actix-web by default. To serve it on axum
instead:

```bash
cargo run -p sample --no-default-features --features axum -- serve
```

`make sample-seed` (migrate, then load `seed.sql`) and `make sample-serve`
(or `make sample-serve-axum`) do the same. The sample's `main.rs` is one
line: its commands are zeste's ([The command line](cli.md)).

Then try a few requests:

```bash
curl 'localhost:8080/stations?search=paris&fields=name,region_path'
curl 'localhost:8080/journeys?day=2030-05-01&include=stops_details'
curl 'localhost:8080/journeys/1/rooms?free_only=true'
curl -H 'Authorization: Bearer alice-token' localhost:8080/reservations
curl -H 'Authorization: Bearer alice-token' -H 'Content-Type: application/json' \
     -d '{"journey": 1, "wagon": 2, "passenger": "00000000-0000-7000-8000-000000000101", "seat": 2}' localhost:8080/reservations
```

The seed data has five users. Each one signs in with a token:

| Token | User |
| --- | --- |
| `root-token` | `root`, a superuser |
| `staff-token` | `sam`, of the railway's staff |
| `alice-token`, `bob-token`, `carol-token` | three travellers |

## What it serves

Each resource shows some features of zeste. The table says who may read
and write each one, and what it shows:

| Resource | Who reads | Who writes | Shows |
| --- | --- | --- | --- |
| `/stations` | everyone | staff | filters on a tree and on another domain, counts, a station by its code (a [segment](actions.md#segments)), a manager in a domain above (a [relation declared apart](crates.md#a-key-that-points-the-other-way)), a deletion that is tried first; a photo ([Files](files.md)); a position, `?near=` ([Geography](geography.md)); answers kept by the [cache](cache.md); as xlsx with columns of its own ([Exports](exports.md)) |
| `/notes`, `/replies`, `/operators` | everyone | everyone | keys that are not integers: a UUID, a code given by the application; keys sent with a prefix (`note_…`) ([Primary keys](models/primary-keys.md)); [nested](nested-routes.md): a station's notes (`/stations/{station}/notes`), those of a station of a region (`/regions/{region}/stations/{station}/notes`), a note's replies (`/notes/{note}/replies`) |
| `/regions` | everyone | staff | a list [without pagination](pagination.md#none), a bare array (`max_rows = 500`); an outline in GeoJSON, `?covers=`, its area ([Geography](geography.md)); a region's stations at `/regions/{region}/stations`, a [named form](nested-routes.md#chains) |
| `/lines` | everyone | staff | [behaviours](behaviours.md): tracking, flags, markdown; a logo and a gallery ([Images](images.md)) |
| `/images` | everyone | staff | an image's size read from its file; resized copies at `/media/…--cover_256.webp` |
| `/trains` | signed in | staff | nested lists, sums with a condition; [pages by limit and offset](pagination.md#limit-offset) |
| `/trains/{train}/wagons` | signed in | staff | a resource served [under its parent](nested-routes.md) only (`flat = false`), its train set from the URL |
| `/journeys` | everyone | staff; `delay` the drivers too (`group("drivers")`) | checks between fields, actions with typed parameters and a body; the distance between two stations |
| `/reservations` | their own, or all for staff | signed in | a journey's at `/journeys/{journey}/reservations` ([Nested routes](nested-routes.md)); permission modes, a creation checked under a lock; [read by a cursor](pagination.md#cursor); a confirmation by [mail](mail.md); logged with their body by the [audit log](audit.md); a cancellation [throttled](throttling.md), ten a minute per user |
| `/dashboard` | signed in | staff | a [view](views.md): the railway's figures, two methods on one path, a segment (`/dashboard/stations/{station}`) |
| `/signals/departed` | — | staff | an [endpoint](views.md#an-endpoint-a-view-of-one-action): what the signalling system calls when a train leaves, never [throttled](throttling.md#none) |

The application is given every [plugin](plugins.md) of zeste, in `app()`
(`sample/src/lib.rs`):

- metrics at `/metrics` ([Metrics](metrics.md)), and `/status` and
  `/ready` ([Health](health.md));
- the [cache](cache.md), in memory, or in Redis when `ZESTE_CACHE_URL`
  names one;
- the storage of [files](files.md), in `./media` or where `ZESTE_STORAGE`
  says (a folder, an S3 bucket), with resized copies of the
  [images](images.md);
- [mail](mail.md), written to the console, or sent where `ZESTE_MAIL_URL`
  says (SMTP, Mailgun);
- [exports](exports.md) of the lists as xlsx and CSV;
- signing in with [zeste-auth](signing-in.md): tokens, passwords, reset
  codes by mail. The simple tokens of the seed data still work;
- [jobs](jobs.md): journeys marked as arrived every minute, and queued
  mail, run by `cargo run -p sample -- jobs-work`;
- its documentation at `/docs` ([API documentation](docs.md)): each user
  sees what the rules let them call;
- the [audit log](audit.md), in the table `zeste_audit`;
- [throttling](throttling.md): 100 requests a minute per address without
  a user, 1000 per user, counted in the cache's store.
- a site beside the API: the stations' pages for travellers, at
  `/site/stations` and `/site/stations/{code}`, a [page set](pages/page-sets.md)
  (`network-pages`) searched, filtered, ordered and kept a minute, and
  `zeste_redirect`'s old addresses ([Pages](pages/index.md)).

## Its tests

`sample/tests/` is where zeste itself is tested on PostgreSQL:

```bash
export ZESTE_TEST_DATABASE_URL=postgres://zeste:zeste@127.0.0.1:54329/zeste_sample
cargo test --workspace --all-features
```

`make test` does the same, and also sets the addresses of Redis, S3 and
Mailpit from `docker-compose.yml`. Without `ZESTE_TEST_DATABASE_URL`, the
tests that need a database fail and say why; `make test-nodb` runs them
with `ZESTE_TEST_SKIP_DATABASE=1`, so that only those that need nothing
run. Redis, S3 and SMTP are optional: a test that needs one of them is
skipped when its variable is not set. Each test works in a schema of its
own, built by the application's migrations (see [The
tests](cli.md#the-tests)).

`make test-e2e` (`ZESTE_CLI_E2E=1`) builds projects with `zeste new` and
`zeste inspect`, and checks them: it is slow, and is run by hand (`make ci`
does not run it).

| File | What it tests |
| --- | --- |
| `api_actix.rs`, `api_axum.rs` | the same HTTP cases (`common/api_cases.rs`) on both frameworks |
| `db.rs` | the query layer: relations (also between crates), trees, aggregates, loaders, unions, locks |
| `inferred.rs` | the rows of a query that selects columns, read without their type written |
| `model_writes.rs` | an object written by itself: insert, save, update, refresh, delete; the model's behaviours |
| `migrations.rs` | making and applying migrations as the models change |
| `schema.rs` | the models, the migrations and the database agree; the relations between crates hold |
| `inspect.rs` | the schema the migrations build, read back, is what the models describe |
| `foreign_tables.rs` | tables no model describes: what a deletion does to them, what `dbcheck` checks |
| `databases.rs` | the primary, a replica, reading after writing |
| `geography.rs` | positions, outlines and distances with PostGIS |
| `openapi.rs` | the OpenAPI document, frozen in a snapshot |
| `routes.rs` | routes that are not resources, in a domain and in the application |
| `cors.rs` | CORS preflights and headers, on both frameworks |
| `auth.rs` | signing in with zeste-auth: tokens, refresh, passwords, reset and sign-in codes by mail, limits |
| `exports.rs` | lists as xlsx and CSV |
| `jobs.rs` | jobs: queued in a transaction, scheduled, retried, exclusive, timed out |
| `mail.rs` | a reservation confirmed by mail, in memory, by SMTP (Mailpit, when `ZESTE_TEST_SMTP_URL` names it) and by a Mailgun the test plays |
| `operations.rs` | `#[resource(without(..))]`: operations taken away, and their routes |
| `panics.rs` | a panic in a resource, a hook, a plugin's route or a route of `Api::axum`/`Api::actix` is a 500, and the next request is answered, on both frameworks |
| `pool.rs` | a pool without a free connection (a 503), a statement ended by `statement_timeout`, settings that are not numbers |
| `plugins.rs` | a plugin of the test's own (a hook, a route, an observer, a service), then each of zeste's; Redis and S3 when `ZESTE_TEST_REDIS_URL` and `ZESTE_TEST_S3_URL` name them |
