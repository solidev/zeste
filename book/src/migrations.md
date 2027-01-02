# Migrations

When you change a model, the database must change with it. In Django,
`makemigrations` writes a migration file, `migrate` applies it, and
`showmigrations` tells you where a database stands. zeste works the same
way, with the same three steps:

| Django | zeste |
| --- | --- |
| `python manage.py makemigrations` | `zeste make` |
| `python manage.py makemigrations --check` | `zeste check` |
| `python manage.py migrate` | `zeste migrate` |
| `python manage.py showmigrations` | `zeste status` |
| `python manage.py migrate --fake` | `zeste migrate --fake` |
| `python manage.py migrate <app> --fake` | `zeste migrate --fake --only <domain>` |
| `python manage.py migrate --fake-initial` | `zeste migrate --fake-initial` |
| `python manage.py dumpdata`, `loaddata` | `zeste dumpdata`, `zeste loaddata` ([Fixtures](#fixtures)) |
| `python manage.py sqlmigrate` | not needed: the migration *is* SQL |
| the `django_migrations` table | the `zeste_migrations` table |

zeste makes four choices of its own:

- the migration files are **plain SQL**, not code;
- a **rename is a question** that `make` asks you, as Django does;
- there is **no going back**: to undo a change, you write a new migration;
- the migrations are **compiled into the binary**, so a deployed server
  needs no source tree to migrate its database.

## A first migration

Say you add a field to the `Station` model of the sample:

```rust
// sample/crates/network/network-models/src/station.rs
pub struct Station {
    // …
    /// A photo of the station: its key in the storage.
    #[column(max_length = 500)]
    pub photo: Option<zeste::db::types::File>,
}
```

You ask zeste to write the migration:

```bash
zeste make
```

```text
network 0003_station_photo
    add network_station.photo
```

`make` has written a new file in the folder of the domain's migrations.
It is plain SQL, and you can read it before anything runs:

```sql
-- zeste migration: network 0003_station_photo

-- add network_station.photo
ALTER TABLE "network_station" ADD COLUMN "photo" character varying(500);
```

`zeste status` lists every migration, in the order they are applied, with
`[x]` for the ones the database has and `[ ]` for the others:

```text
[x] network 0001_initial
[x] accounts 0001_initial
[x] network 0002_keys
[ ] network 0003_station_photo
```

Then you apply what is missing:

```bash
zeste migrate
```

```text
applied network 0003_station_photo
```

`zeste …` runs the application's own binary (`cargo run -p app -- …`),
with the project's `.env` as its environment. The database is
`DATABASE_URL`, or the one you give with `--database URL`. See
[The command line](cli.md).

## Why the migrations are plain SQL

A Django migration is Python code: a list of operations
(`AddField`, `AlterField`, `RunPython`…) that Django turns into SQL when it
runs. zeste writes the SQL itself, once, into the file. There are three
reasons for this:

- **What you review is what runs.** There is no translation step left. A
  reviewer, or a database administrator who does not know Rust, reads the
  exact statements the database will receive.
- **The file is yours to edit.** `make` writes the first draft. You may
  then add a statement, a data step or a backfill: where Django needs a
  `RunPython` or a `RunSQL` operation, you write the SQL in the file.
- **Old migrations never break.** A Django migration imports historical
  models, and old migrations can stop working when the code around them
  changes. A SQL file depends on nothing in your code, so it runs the same
  way in five years.

To know what changed since the last migration without code, zeste keeps a
second file beside each migration: the schema of the domain once that
migration is applied (see [the files of a domain](#a-domains-migrations)).
This is what Django rebuilds by replaying its migrations in memory.

## A domain's migrations {#a-domains-migrations}

A *domain* is one crate of models, like a Django app (see the
[glossary](glossary.md)). Each domain has its own folder of migrations,
inside its models crate:

```text
network-models/migrations/
  0001_initial.sql
  0001_initial.state.json
  0002_keys.sql
  0002_keys.state.json
  embedded.rs
```

- **The `.sql` file is the migration.** Its first lines say what it is
  and which migrations of other domains it depends on. `make` writes it,
  and then it belongs to you.
- **The `.state.json` file is the schema of the domain** once the migration
  is applied: its tables, columns, keys, indexes. The next `make` compares
  the models with it. This is why making a migration needs no database,
  and why `make` can see that a column was perhaps renamed.
- **`embedded.rs` lists the files for the compiler.** `make` keeps it up to
  date; do not edit it by hand.

The crate gives its domain to the application with a function, usually
called `migrations()`:

```rust
// sample/crates/network/network-models/src/lib.rs
pub fn migrations() -> zeste::migrations::Domain {
    zeste::migrations::domain!("network", schema()).extension("postgis")
}
```

The `domain!` macro takes the domain's name and its tables (the
`schema()` function of the crate), and compiles in the files of the
crate's `migrations` folder. The application lists every domain in its
[`app()`](cli.md#the-application-described-once):

```rust
// sample/src/lib.rs
zeste::Application::new("The railway", env!("CARGO_PKG_VERSION"))
    .models(network_models::migrations())
    .models(accounts_models::migrations())
    // …
```

`zeste add domain` creates a new models crate with an empty index,
`migrations/embedded.rs`, so that the crate builds before its first
migration exists. A crate you write by hand, or whose folder you emptied,
has none, and does not compile (`couldn't read …/migrations/embedded.rs`):
any command of the tool that builds the application (`zeste make`,
`zeste check`…) writes it first, and says so.

### Extensions, types and functions the tables need

Some tables need something that is not a table: a PostgreSQL extension
(`postgis`, `vector`), or a type, a function or a text search
configuration. You declare it on the domain, and the domain's migrations
create it before the tables:

```rust
zeste::migrations::domain!("classify", schema())
    .extension("vector")
    .object("TYPE", "classify_embedding_kind", include_str!("../sql/classify_embedding_kind.sql"))
```

- `.extension(name)` is created with `CREATE EXTENSION IF NOT EXISTS`.
- `.object(kind, name, sql)` is created by the SQL you give. `kind` is the
  word that follows `DROP` to remove it (`TYPE`, `FUNCTION`…). An
  enumerated type is better derived ([below](#enum-types)): its changes
  are then written for you.
- `.function(f::FUNCTION, sql)` is a function a query calls, declared by
  [`zeste::sql_function!`](queries/expressions.md#sql-function): an object
  named by its signature (`folded(text)`). `zeste check` refuses SQL that
  does not create a function of that name.

### Materialized views {#materialized-views}

A statistics page reads a few figures computed over many rows: each
region's stations and platforms. Computed at each request, they cost a
scan; kept in a **materialized view**, they are read as a small table,
and computed again when the application says (every hour, after an
import).

```rust
// sample/crates/network/network-models/src/lib.rs, region_stats.rs
zeste::migrations::domain!("network", schema())
    // …
    .materialized_view::<RegionStats>(include_str!("../sql/region_stats.sql"), &["region_id"])

/// Each region's stations and platforms: the materialized view
/// `network_region_stats`, not a table, so in no list of the domain's tables.
#[derive(Debug, Clone, Model)]
#[model(table = "network_region_stats", pk = "region_id")]
pub struct RegionStats {
    pub region_id: i64,
    pub stations: i64,
    pub platforms: i64,
}
```

```sql
-- sample/crates/network/network-models/sql/region_stats.sql
SELECT region_id,
       CAST(count(*) AS bigint) AS stations,
       CAST(sum(platforms) AS bigint) AS platforms
FROM network_station
GROUP BY region_id
```

- **The view is a model** (`RegionStats`), whose table is the view's
  name and which no domain lists among its tables: queries read it as
  any model (`Query::<RegionStats>::new()`, a `Row` of it, a read-only
  [resource](resources.md)).
- **`make` writes it**, after the domain's tables: `CREATE MATERIALIZED
  VIEW … WITH DATA` and, for the columns given, the unique index a
  refresh that blocks no reader needs (`network_region_stats_unique`).
  When its query changes, or anything else of the domain (a column a
  view reads cannot change under it), the migration drops it first and
  makes it again last.
- **It is what it was at its last refresh.** `db.refresh::<RegionStats>()`
  computes it again without blocking its readers (`REFRESH MATERIALIZED
  VIEW CONCURRENTLY`, its unique index needed);
  `db.refresh_blocking::<RegionStats>()` blocks them, for a view without
  one. A refresh is a write to the view for the [cache](cache.md): its
  entries that read it are stale.
- **On a schedule**, by the [jobs](jobs.md) plugin: `Jobs::new()
  .refresh::<RegionStats>("0 * * * *")` (the job `zeste.refresh_view`);
  queued after an import, `jobs.queue(&ctx.db, RefreshView { view:
  RegionStats::TABLE.into(), blocking: false })`.

`zeste dbcheck` does not compare a view's columns with its model yet: a
mistake is found by the first read.

> **Coming from Django:** Django has no materialized views; projects write
> a `RunSQL` migration and a model with `managed = False`
> (django-pgviews), and a cron job that runs `REFRESH`.

## Writing migrations: `make` and `check`

`zeste make` compares each domain's models with the state its last
migration recorded, and writes a migration for each domain that changed.
It reads no database. The first migration of a domain is named
`initial`; a later one is named after what it does when it does one thing
(`0003_station_photo`), and `changes` otherwise. `--name` gives your own
name: `zeste make --name add_photos`. Every domain that changed gets a
migration of that name: to name each its own, change one domain at a
time.

Most changes of a model become one SQL statement each:

| You change the model | The migration has |
| --- | --- |
| a new model, a new link table | `CREATE TABLE`, then its keys |
| a model removed | `DROP TABLE` |
| a field added or removed | `ADD COLUMN`, `DROP COLUMN` |
| a type, a length | `ALTER COLUMN … TYPE … USING` ([spatial types](#spatial-types)) |
| `Option` added or removed | `DROP NOT NULL` / `SET NOT NULL` |
| a default | `SET DEFAULT` / `DROP DEFAULT` |
| a foreign key, its target, its `on_delete` | the constraint and its index |
| an index, a uniqueness, a condition | `CREATE INDEX`, `ADD CONSTRAINT`, or their drop |
| the name of a constraint or of an index | a rename |

`zeste check` writes nothing. It fails when a model changed and has no
migration yet, as Django's `makemigrations --check` does. It also fails
when the models do not hold together across domains (a key to a table
that does not exist, two constraints with the same name), or when a
folder's `embedded.rs` is not what the folder has, or when the binary was
built before its migrations were written. Run it in CI.

The sample also runs the same check with its tests
(`sample/tests/schema.rs`, through [`zeste::testing::check`]), so
`cargo test` fails when a model changed without its migration.

### When a column was renamed {#renames}

When a column (or a table) disappeared and another one of the same shape
appeared, `make` cannot know whether you renamed it or replaced it. So it
asks you, as Django does:

```text
Was network_station.code renamed to network_station.reference? [y/N]
```

If you answer yes, the migration has a `RENAME`, and the data stays. If you
answer no, the old column is dropped, with its data, and the new one is
added empty.

When nobody can answer (in a script, in CI), give the renames beforehand.
A column is `table.old=new`, and a table is `old=new`:

```bash
zeste make --rename network_station.code=reference
zeste make --rename network_stop=network_station
```

Without a terminal and without `--rename`, the answer is no. A `--rename`
that matches no change is refused, and no migration is written: a column
misspelt there would be dropped with its data.

### A spatial column's type {#spatial-types}

A type change is a cast of the rows: `USING "title"::varchar(200)`.
PostGIS refuses some casts as soon as a row does not fit, so for a
`geography` or `geometry` column `make` writes the function that converts
the rows:

| The column goes from … to … | `USING` |
| --- | --- |
| a shape to its multi-shape: [`Polygon`](api:zeste::db::geo::Polygon) to [`MultiPolygon`](api:zeste::db::geo::MultiPolygon) | `ST_Multi(…)` |
| one SRID to another | `ST_Transform(…, srid)`, or `ST_SetSRID` when the rows had none |
| `geography` to `geometry` or back, a shape to any shape | the cast |

```sql
ALTER TABLE "locations_geocommune" ALTER COLUMN "shape" TYPE geography(MultiPolygon,4326)
    USING ST_Multi("shape"::geometry)::geography(MultiPolygon,4326);
```

What no function converts for sure, such as a `MultiPolygon` back to a
`Polygon` or a [`Point`](api:zeste::db::geo::Point) to a `Polygon`, is written as the cast, under a
`-- TO COMPLETE` line (below): you write the conversion, or check that
every row fits.

### An enumerated type's labels {#enum-types}

The types of the [`EnumType`](models/custom-types.md#enum-types) columns
are the domain's: its first migration that needs one creates it, before
its tables, and drops it once no model uses it. When the enum's variants
change, `make` writes what PostgreSQL does for each change:

| The labels … | `make` writes | What it costs |
| --- | --- | --- |
| gain one | `ALTER TYPE … ADD VALUE 'v' AFTER 'w'`, **in a migration of its own** | nothing: no rewrite, no lock on the tables |
| rename one (you say so: asked, or `--rename driver_grade.driver=pilot`) | `ALTER TYPE … RENAME VALUE` | nothing: the rows follow |
| lose one, or change order | a new type, every column of the domain converted, the old type dropped, under `-- TO COMPLETE` | each table rewritten under an exclusive lock; it fails, whole, while a row holds a label removed |

A label added has its migration because PostgreSQL refuses to use it in
the transaction that added it (`unsafe use of new value`), and each
migration is a transaction: a default set to the new label is in the
next migration.

```sql
-- zeste migration: fleet 0004_driver_grade_labels

-- driver_grade adds senior
ALTER TYPE "driver_grade" ADD VALUE 'senior' AFTER 'instructor';
```

Before applying a removal, `zeste dbcheck` says which rows hold the label
(as for a column of choices); change them in the migration, above its
statements, then remove the `-- TO COMPLETE` line. Nothing is lost when
it fails: the migration's transaction is rolled back.

A text column that becomes an `EnumType` is converted through its text,
under `-- TO COMPLETE` too: a row whose value is no label makes it fail.

**Deploying**: a label added, migrate first then deploy the binary that
writes it; a label removed or renamed, deploy first. An enumerated type
declared as SQL (`.object("TYPE", ..)`) that changed while columns use it
is written under `-- TO COMPLETE`: dropping it would fail; derive its enum
instead, or write the `ALTER TYPE` yourself.

### A new required field: what only you can write {#what-only-you-can-write}

A new field that is not an `Option` and has no default is a problem for
the rows that already exist: they have no value for it. Django asks you
for a one-off default when you run `makemigrations`. zeste writes the
migration in three steps and leaves the middle one to you:

```sql
ALTER TABLE "network_station" ADD COLUMN "rank" integer;
-- TO COMPLETE: the rows that exist need a value. Write it here, then remove this line:
-- UPDATE "network_station" SET "rank" = …;
ALTER TABLE "network_station" ALTER COLUMN "rank" SET NOT NULL;
```

The column is added empty, you fill it, and then it becomes required.
`make` tells you which file is waiting:

```text
network 0007_station_rank
    add network_station.rank
    TO COMPLETE before it can be applied: "…/0007_station_rank.sql"
```

A migration that still has a `-- TO COMPLETE` line is not applied:
`migrate` stops there and applies nothing after it. Write the `UPDATE`,
remove the line, and migrate again.

## Applying migrations: `migrate` and `status` {#applying}

`zeste migrate` applies, in order, every migration the database does not
have yet.

- **Each migration runs in its own transaction.** A migration that fails
  leaves nothing of itself behind, and nothing after it is tried. You fix
  the file and run `migrate` again.
- **What is applied is recorded** in a table, `zeste_migrations`, with a
  fingerprint of the file's text. The table is created by the first
  `migrate`; `status` only reads it, and changes nothing in the database.
- **`zeste status` shows an edited migration.** A migration whose file
  changed after it was applied is marked `[!] edited since it was
  applied`, and `migrate` warns of it. Editing it does not apply the
  change: write a new migration instead.
- **`migrate` warns about forgotten migrations.** If the binary's models
  have changes that no migration has, it says so before it applies the
  others.

### Migrating when the server starts

Several processes can migrate the same database at once, for example the
instances of a deployment that start together. One of them applies each
migration; the others wait, then find it done. So an application can
safely migrate when it starts:

```rust
zeste::migrations::migrate(&db, sample::app().migrations(), false).await?;
```

The last argument is `fake` (see [below](#taking-over-a-database)). A
deployed binary needs no source tree: it applies the migrations that were
compiled into it.

> **Coming from Django:** there is no `migrate <app> 0002` to go back to
> an older migration, and no reverse operation in a migration. To undo a
> change, change the model back and run `make`: the new migration does
> the opposite of the old one.

## Migrations across domains {#between-domains}

A migration comes after the one before it in its domain. When its foreign
keys point to tables of another domain, it also comes after the migration
of that domain that creates those tables. `make` writes these
dependencies as `-- depends:` lines at the top of the file, and `migrate`
finds an order that respects them all:

```sql
-- zeste migration: network 0002_keys
-- depends: accounts 0001_initial
```

Two domains can point to each other. In the sample, a station has a
manager (a user of `accounts`), and a user has a home station (in
`network`). Neither domain's first migration can come after the other's.
`make` then does what Django's `makemigrations` does in that case: it
creates the tables first, without the keys between them, and adds those
keys in a second migration of each domain:

```text
network  0001_initial      the stations, without their key to the users
accounts 0001_initial      the users, without their key to the stations
network  0002_keys
accounts 0002_keys
```

Deleting the migrations of only one of the two, to make them again, would
put them in a circle: the new first migration would come after the other
domain's last one, which comes after it. `make` refuses it, names the
circle, and writes nothing. Delete those of both domains (when no database
has them yet), and make them together.

## Naming constraints and indexes {#names}

zeste gives a name to every constraint and index it creates:
`<table>_<columns>_idx` for an index, `_key` for a unique column, `_fkey`
for a foreign key. You can give any of them another name. This is how a
model describes a database that already exists, created by Django for
example, whose names are not zeste's:

| On | The name is given with |
| --- | --- |
| a foreign key | `#[fk(Target, constraint = "…", index = "…")]` |
| a unique column | `#[column(unique = "…")]` |
| an indexed column | `#[column(index = "…")]` |
| `#[index(on(..))]`, `#[unique(on(..))]` | `name = "…"` |
| a condition | `#[check(name = "…", sql = "…")]` |

If you change a name on the model, the next migration renames the
constraint or the index in the database.

## Taking over a database {#taking-over-a-database}

Sometimes the tables already exist: a Django application, or another
program, created them, and zeste now takes over. You write the models that
describe these tables (zeste can write them for you: see
[Starting from a database](inspect.md)), and `make` writes their first
migrations as usual. But these migrations must not run, since the tables
are already there. You record them as applied instead, as Django's
`migrate --fake` does:

```bash
zeste migrate --fake
```

`--fake` records every migration the database does not have, and runs
none. A `-- TO COMPLETE` line does not stop it.

Often only some domains already exist in the database, and the others are
new: the application's own tables, which zeste must create. `--only`
chooses the domains, as `migrate <app> --fake` does in Django:

```bash
zeste migrate --fake --only locations,structures,users   # recorded, not run
zeste migrate                                            # the others, run
```

`--only` puts the migrations of every domain in order, so it knows the
dependencies between domains, and then applies only those of the domains
you named. A migration that depends on another domain (because one of its
keys points to that domain's table) is refused until that other domain is
applied or recorded. For example, `zeste migrate --only documents` is
refused while the `users` migrations that `documents` points to are not
in the database.

### Recorded when the tables are there: `--fake-initial` {#fake-initial}

A deployment that runs the same command on every database (a new one,
and one another program made) records each domain's first migration
when its tables are already there, and runs it otherwise, as Django's
`migrate --fake-initial`:

```bash
zeste migrate --fake-initial
```

- A domain's **first** migration (the first it has, applied or not): when
  **every** table it creates (`CREATE TABLE "…"`) is in the database, it
  is recorded, not run; when **none** is, it runs.
- **Some** of them only: refused, the database is neither one zeste takes
  over nor an empty one: "fleet 0001_initial creates 2 tables, and the
  database has 1 of them (fleet_train): --fake-initial records a first
  migration whose tables are all there, or runs one whose tables none
  are".
- The domains' other migrations run, as `migrate` runs them.
- It reads only that the tables exist: their columns are
  [checked first](#checking-the-models-against-the-database-first).
  `--only` chooses the domains with it too. In code:
  [`migrate_fake_initial(&db, domains, only)`](api:zeste::migrations::migrate_fake_initial).

### Checking the models against the database first

Before you record anything, check that the models describe the database
faithfully. Two commands compare them:

- `zeste dbcheck` compares tables, columns and types
  (`db.check_schema(&tables)` in code).
- `zeste constraints` compares constraints and indexes, by name and by what
  they are. With `--sql`, it prints the `RENAME` statements that would give
  the database the models' names.

```bash
zeste dbcheck
zeste constraints          # what differs, by name and by what it is
zeste constraints --sql    # the renames that give the database the models' names
```

`zeste verify` goes further: it applies every migration to an empty schema
and compares the result with the models. With `--against URL`, it also
compares it with the database the models were written from (see
[Starting from a database](inspect.md#the-round-trip)).

## Fixtures: `dumpdata` and `loaddata` {#fixtures}

The rows of tables, as JSON, written to a file and read back: a demo's
data, a test's, a few reference tables moved from one database to
another. The format is Django's, so that a fixture `manage.py dumpdata`
wrote loads into zeste's tables:

```bash
zeste dumpdata network_region network_station --output stations.json
zeste dumpdata                       # every table of the application
zeste loaddata stations.json users.json
```

```json
[
  {"model": "network_region", "pk": 3, "fields": {"name": "Bretagne", "parent_id": null, "restricted": false, "shape": null}},
  {"model": "network_station", "pk": 3, "fields": {"code": "BRE", "name": "Brest", "region_id": 3, "platforms": 6, …}},
  {"model": "accounts_user", "pk": 2, "fields": {"username": "alice", …, "groups": [2]}}
]
```

- **`model`** is a table's name, or Django's label: `network.station` is
  the table `network_station`.
- **`fields`** are the columns but the key. A key's field may be named as
  Django names it (`region` for `region_id`). A many-to-many relation is
  the list of the related keys, under the relation's name (`groups`).
- **The values** are PostgreSQL's JSON of each column (`row_to_json`),
  read back by PostgreSQL (`json_populate_recordset`): dates, arrays,
  `jsonb`, geographies, vectors, enumerated types make the round trip.

`loaddata` writes **every file in one transaction**: all the rows, or
none. Each row goes in after those its keys name, whatever the files'
order, in its own table (a tree's parent) as in two tables that point to
each other: a `CHECK` that wants a key finds it. Only when rows name each
other in a loop is one of their keys, a nullable one, set once every row
is in. A row whose key is there is **updated**, not doubled (a
fixture loaded twice changes nothing). A many-to-many list replaces the
row's links (it runs no hook). The identities are set past the keys loaded: the next row
the application makes gets a key of its own.

In code (a test's data, a command of the application's):
[`zeste::db::fixtures::dump(&db, &tables)`](api:zeste::db::fixtures::dump)
and [`load(&db, &tables, &objects)`](api:zeste::db::fixtures::load), with
`app.schema()` for the tables.

> **Coming from Django:** the same format; `--natural-foreign`,
> `--exclude` and the other formats (YAML, XML) are not there. A test
> loads its data with [`#[zeste::test(seed = "…")]`](testing.md), SQL.

## Reference

### The commands

```bash
zeste make [--name NAME] [--rename OLD=NEW]...   # write what changed in the models
zeste check                 # fail if a change has no migration
zeste status                # on DATABASE_URL, or --database URL
zeste migrate [--fake] [--fake-initial] [--only a,b]
zeste constraints [--sql]   # the constraints and indexes that differ
zeste verify                # every migration on an empty schema, compared with the models
zeste verify --against URL [--schema S]   # … and with that database
```

`make` and `check` read no database, and refuse `--database`. `status`,
`migrate` and `constraints` read `DATABASE_URL` or `--database URL`.

| Command | What it does |
| --- | --- |
| `make` | writes a migration for each domain whose models changed; asks about renames |
| `make --name NAME` | names the new migrations `NNNN_<name>` |
| `make --rename old=new` | a table renamed, answered beforehand |
| `make --rename table.old=new` | a column renamed, answered beforehand (`table` is the new table name) |
| `check` | fails if the models do not hold together, if a change has no migration, or if an `embedded.rs` is stale; without the source tree (in an image), compares the models with the migrations compiled in, and says so |
| `status` | every migration in order: `[x]` applied, `[ ]` not, `[!]` edited since it was applied |
| `migrate` | applies what the database does not have, each migration in a transaction |
| `migrate --fake` | records the migrations without running them |
| `migrate --fake-initial` | records a domain's first migration when its tables are all there, runs it when none is ([`--fake-initial`](#fake-initial)) |
| `migrate --only a,b` | only the migrations of these domains (with `--fake` or without) |
| `migrate --to stats` | the domains whose models are in the database `stats` (`#[model(database = "stats")]`), at `DATABASE_URL_STATS` or `--database`; without `--to`, the default database's ([Several databases](databases.md)) |
| `constraints` | the constraints and indexes the models and the database do not have alike |
| `constraints --sql` | the statements that rename them to the models' names |
| `verify` | applies every migration to a temporary schema, compares it with the models, drops the schema |

### In code

An application that does not use [`zeste::cli`] can call the same commands
itself, with the arguments of the command line (without the program's
name; `status` and `migrate` then take the database's address as their
first argument):

```rust
zeste::migrations::run(app.migrations(), &args).await?;
```

The functions behind the commands are in [`zeste::migrations`]:

| Function | Does |
| --- | --- |
| [`migrate(&db, domains, fake)`](api:zeste::migrations::migrate) | `zeste migrate`, `zeste migrate --fake` |
| [`migrate_only(&db, domains, Some(&["a", "b"][..]), fake)`](api:zeste::migrations::migrate_only) | `zeste migrate --only a,b` |
| [`status(&db, domains)`](api:zeste::migrations::status) | `zeste status`: a `Status` per migration (`domain`, `name`, `applied`, `changed`) |
| [`make(domains, &mut ask, name)`](api:zeste::migrations::make) | `zeste make`; `ask` answers the renames ([`NoRename`](api:zeste::migrations::NoRename), [`Renames(..)`](api:zeste::migrations::Renames)) |
| [`pending_changes(domains, &mut ask)`](api:zeste::migrations::pending_changes) | what `check` reports: the changes without a migration |

### The files

| File | Written by | Holds |
| --- | --- | --- |
| `NNNN_name.sql` | `make`, then you | the SQL; a `-- zeste migration:` line, then `-- depends: <domain> <name>` lines |
| `NNNN_name.state.json` | `make` | the schema of the domain after this migration |
| `embedded.rs` | `make` (and `zeste add domain`, empty) | the list of files compiled into the binary |
| `zeste_migrations` (a table) | `migrate` | `domain`, `name`, `applied_at`, `fingerprint` |
