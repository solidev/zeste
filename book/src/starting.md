# Starting a project

In Django, `django-admin startproject` writes a project and
`manage.py startapp` adds an app to it. zeste has one tool for both jobs:
the `zeste` command. It writes a new project that builds, passes its
checks and serves an (empty) API. Then it grows the project one piece at
a time: a domain, a model, a resource.

This chapter describes the project commands of the tool: `zeste new`,
`zeste add` and `zeste doctor`. For a guided first project, follow the
[tutorial](tutorial/index.md). To start from a database that already
exists (as Django's `inspectdb` does), read [Starting from a
database](inspect.md).

## Installing the tool

You install the tool once, from crates.io:

```bash
cargo install zeste-cli
cargo install zeste-pages-cli   # `zeste add pages`, for a site
```

This installs `zeste`, and `cargo-zeste`. The second one lets you type
`cargo zeste …` instead of `zeste …`; both do the same thing.

**Commands of tools of their own**, cargo's way: `zeste xyz …` that the
tool does not know runs `zeste-xyz …` when one is on the `PATH` (else the
application's own command, `zeste migrate`), and `zeste add kind …` runs
`zeste-add-kind …`: `zeste add pages` is `zeste-add-pages`, from the crate
`zeste-pages-cli`. Such a tool gets the project's root in `ZESTE_PROJECT`,
and writes the project with `zeste-cli` as a library
(`zeste_cli::project`, `zeste_cli::add`, `zeste_cli::edit`,
`zeste_cli::names`), as `zeste add` does.

## Creating a project

```bash
zeste new library --domain catalog
```

This creates the folder `library/`. The name of the folder is the name of
the project. `--domain catalog` also creates a first *domain*, called
`catalog`. A domain is a part of the application about one subject, a bit
like a Django app; it is made of several crates, one per *layer*.
[Organising an application](crates.md) explains why. You can repeat
`--domain` to create several domains at once, or leave it out and add
them later.

The tool writes these files:

```text
library/
  Cargo.toml             the workspace
  docker-compose.yml     a PostgreSQL for development
  .env, .env.example     DATABASE_URL, BIND, the test database
  .gitignore
  README.md
  app/
    Cargo.toml
    src/lib.rs           app(): the application, described once
    src/main.rs          one line: zeste's commands
    tests/schema.rs      two tests: what `zeste check` checks, and the
                         migrations applied to a database
  crates/
    catalog/
      catalog-models/    the models: schema(), migrations(), migrations/embedded.rs
      catalog-api/       the resources: api()
```

The workspace's `Cargo.toml` lists its members with a glob,
`["app", "crates/*/*-*"]`, so a new crate needs no edit there. It also
says where zeste is (see [Where the project finds zeste](#where-the-project-finds-zeste)).

The application crate, `app/`, is the equivalent of Django's
`settings.py` and `urls.py` together. Its `src/lib.rs` has one function,
`app()`, that puts the domains together:

```rust
// app/src/lib.rs
{{#include ../tutorial-project/out/generated/p1/app/src/lib.rs:9:}}
```

Its `src/main.rs` is one line. It hands the application to zeste's command
line, which gives you `make`, `migrate`, `serve` and the other commands
(see [The command line](cli.md)):

```rust
// app/src/main.rs
{{#include ../tutorial-project/out/generated/p1/app/src/main.rs:3:}}
```

The title of the application (`"Library"`) comes from the folder's name.
It is the title of the OpenAPI document; `--title` sets another one.

## Running the new project

The project is ready to run:

```bash
cd library
docker compose up -d       # starts PostgreSQL
zeste check                # the models and their migrations agree
zeste migrate              # creates the tables
zeste serve                # http://127.0.0.1:8080
```

`docker-compose.yml` starts a PostgreSQL 18 on port 5432, with a user, a
password and a database named after the project. Its data is kept in
memory: it is lost when the container stops. If a PostgreSQL already
runs on port 5432 on your machine, change the port in
`docker-compose.yml` and in `.env`.

`.env` holds the settings for development:

```bash
{{#include ../tutorial-project/out/generated/p1/.env}}
```

The `zeste` tool reads this file and gives its variables to the
application when it runs a command. A variable that is already set in your
shell wins over the file. `cargo test` reads only
`ZESTE_TEST_DATABASE_URL` from it. `.env` is in `.gitignore`;
`.env.example` is the copy you commit. [Settings](settings.md) lists
every variable zeste and its plugins read.

`zeste serve` asks the database whether it answers and whether its
migrations are applied before it listens, and says what is wrong, in its
log and on the standard error. It starts all the same:

```text
{{#include ../tutorial-project/out/x-serve-unmigrated.txt:3:4}}
```

## Your part: the checks

A new project builds, passes `zeste check` and passes its tests. Keeping
it so is the developer's part of zeste's promise, that a mistake is found
before production:

```bash
cargo build                # the derives and the types: names, types
zeste check                # the application as a whole: migrations, extensions, options
cargo test                 # the same, and the migrations on a database
zeste verify               # when migrations have SQL written by hand
```

The tests that `zeste new` writes, in `app/tests/schema.rs`, run `zeste
check` (`zeste::testing::check`) and apply the migrations to an empty
schema of `ZESTE_TEST_DATABASE_URL` ([`zeste::testing::check_database`]).
Without that variable, in the environment or in `.env`, the test that
needs it fails: a check that did not run never passes.
`ZESTE_TEST_SKIP_DATABASE=1` skips it on purpose. [What zeste checks, and
when](contract.md) has the whole contract, and what is left for run
time.

> **Coming from Django:** there is no `settings.py`. What Django reads
> from its settings, zeste reads from `app()` (the code) and from
> environment variables (`DATABASE_URL`, `BIND`, and the variables of
> each plugin).

### How the tool finds the project

You can run `zeste` from any folder inside the project. The tool looks for
a `Cargo.toml` with a `[workspace.metadata.zeste]` table, in the current
folder and then in each folder above it:

```toml
[workspace.metadata.zeste]
app = "app"            # the package of the application
crates = "crates"      # where the domains are: crates/<domain>/<domain>-<layer>
```

`app` is required. `crates` is `"crates"` when it is left out.
`languages = ["fr", "en"]` (the master first) and `text_search = { fr =
"french" }` are the application's languages, for its [translated
fields](models/translated-fields.md#languages): the macros read them when
the code compiles. A project
laid out in another way only has to say so here: zeste's own repository
says `app = "sample"` and `crates = "sample/crates"` (see [The railway,
a sample application](sample.md)).

## Adding a domain

```bash
zeste add domain loans
```

This writes the crates of a new domain, `loans-models` and `loans-api`,
and adds them to the application: one dependency per crate in
`app/Cargo.toml`, and one line per crate in `app()`:

```rust
pub fn app() -> zeste::Application {
    zeste::Application::new("Library", env!("CARGO_PKG_VERSION"))
        .models(catalog_models::migrations())
        .models(loans_models::migrations())
        .api(catalog_api::api())
        .api(loans_api::api())
}
```

A domain gets the `models` and `api` layers by default. `--layers` chooses
others, among `models`, `shared`, `ops`, `api` and `pages`:

```bash
zeste add domain accounts --layers models,ops
```

The `models` layer is always there, even when you do not name it. Only
the `models` and `api` crates have a line in `app()`: the other layers are
used by the crates above them.

A new domain's `.models(…)` line goes after the last one. The order of
these lines matters: a domain's models may point only to the models of
the domains before it ([Domains, in an order](crates.md#domains-in-an-order)).
So add the domains in that order.

A domain's name is made of lowercase letters, digits and `-`, and starts
with a letter. `zeste` is refused, because its crates would have the names
of zeste's own crates (`zeste-api`).

## Adding a layer to a domain

```bash
zeste add layer catalog shared
```

This adds a layer that the domain did not have yet. The new crate depends
on the layers of its domain below it (here, `catalog-models`), and the
layers above it now depend on it (here, `catalog-api`). The tool edits
those manifests for you. A dependency on another domain's crate is yours
to add, in the manifest.

## Adding a model

```bash
zeste add model catalog Book title:String year:i32
```

This writes the model in a file of its own, `catalog-models/src/book.rs`
(the model's name in snake case: `RailCar` goes to `rail_car.rs`):

```rust
// crates/catalog/catalog-models/src/book.rs
//! Book: the table `catalog_book`.

use zeste::prelude::*;

/// A book.
#[derive(Debug, Clone, Model)]
#[model(table = "catalog_book")]
pub struct Book {
    pub id: BookId,
    pub title: String,
    pub year: i32,
    // zeste: syntax reminder, delete when done ----------------------------
    // #[column(max_length = 100, unique)]          pub code: String,
    // #[column(max_length = 10, db_default = "'open'")]   pub status: Status,
    //     with #[derive(TextChoices)] enum Status { #[choice("open", "Open")] Open, … }
    // #[fk(Other, on_delete = cascade)]            pub other_id: OtherId,
    //     with use crate::{Other, OtherId}; for a model of this crate
    // #[fk(table = "other_table", on_delete = set_null)]   a key to a domain above
    //                                              pub other_id: Option<zeste::table_key!("other_table")>,
    // on the struct: #[index(on(a, b))]  #[unique(on(a, b))]  #[check(name = "…", sql = "…")]
    // ---------------------------------------------------------------------
}
```

and gives the crate's `lib.rs` its module, its re-export (the crate
names it `catalog_models::Book`) and its table in `schema()`:

```rust
// crates/catalog/catalog-models/src/lib.rs
//! catalog: the models.

mod book;
pub use book::*;

/// The tables of this domain.
pub fn schema() -> Vec<zeste::schema::Table> {
    vec![
        zeste::schema::Table::of::<Book>(),
    ]
}
```

A model in its own file, a resource in its own folder: this is zeste's
recommended layout, described with its reasons in [The files of an
application](style.md).

The table is named `<domain>_<model>` in snake case, as Django names
`<app>_<model>`. Every model gets an `id` key of type `BookId`, the
alias the derive makes beside the model: the key is a book's, and a key
of another table given for it does not compile ([Primary
keys](models/primary-keys.md#typed-keys)).

Each field is given as `name:RustType`, and nothing more. Lengths, keys,
defaults and indexes are written in Rust, in the struct, with the
attributes of [Models](models/index.md). The block of comments recalls their
syntax; delete it once you have read it, or pass `--bare` to leave it out.
A date or a time of `jiff` named alone (`published:Date`,
`at:Timestamp`) is imported from zeste's re-export,
`use zeste::db::jiff::civil::Date;`: the crate needs no dependency. When
a type names `jiff::` (`published:jiff::civil::Date`), the tool adds
`jiff` to the crate's dependencies instead.
A type of the crate's own, written in another of its files
(`author_id:AuthorId`, an enum of choices), is imported from the crate:
`use crate::AuthorId;`.

`add model` writes no migration. You first edit the struct until it is
what you want, and then `zeste make` writes the migration, as Django's
`makemigrations` does:

```bash
zeste add model catalog Book title:String year:i32
# edit the struct: lengths, keys, indexes
zeste make
zeste migrate
```

## Adding a resource

A *resource* is a model served over HTTP, with its list, its detail and
its writes: what Django REST framework calls a `ModelViewSet`, with its
serializer and its filter set. See [Resources](resources.md).

```bash
zeste add resource catalog Book
```

This writes a folder for the resource in `catalog-api/src/books/`:

| File | Holds |
| --- | --- |
| `serializers.rs` | `BookOut`, what is sent: every column of the model; `BookIn`, what can be written: every column but `id` and those a behaviour of the model writes; each generated from the model (`fields = all`) |
| `filters.rs` | `BookFilters`, an empty filter set |
| `views.rs` | `BookResource`: the model, its path, its serializers, its filters, and who may use it |
| `mod.rs` | the three modules, and their types re-exported |

The serializers repeat what the model's attributes say. A foreign key
goes out and comes in under its relation's name, as in DRF
(`#[field(name = "author")]`, `#[input(name = "author", fk)]`, the
target read from the model): an unknown author is an error on the field
`author`. A text with a `max_length` has the same `max_length` in the
input, so a text too long is a message on its field rather than a
database error. A column with a database default is `optional` in the
input, so a creation that leaves it out gets the default. A column of
choices (a [`TextChoices`](api:trait@zeste::TextChoices) enum) is checked by its type, and the enum is
imported.

Then it adds `pub mod books;` and `.resource::<books::BookResource>()` to
`catalog-api/src/lib.rs`. The resource is served at `/books`: the name of
the model in snake case, in the plural. `--path` gives another path.

The tool finds the model in whichever domain's models crate has it. The
model can be in another domain: the api crate then gets a dependency on
that domain's models crate, and on the crates that the model's field
types come from (`jiff`, for instance). When two domains have a model
of that name, say which one with `--models DOMAIN`.

The keys' targets are not named in what it writes (`fk` reads them from
the model), so a key into another domain needs no dependency of its own;
code you write that names that domain's models does.

### Who may use the new resource

The resource that the tool writes is for the staff only:

```rust
// crates/catalog/catalog-api/src/books/views.rs
/// The staff read and write the books.
#[derive(Resource)]
#[resource(
    model = Book,
    path = "books",
    out = BookOut,
    filters = BookFilters,
    input = BookIn,
    delete
)]
#[rule(staff)]
pub struct BookResource;
```

This is on purpose. What a generator leaves open by default is what gets
deployed open, so you have to ask for it: `--rule anyone`,
`--rule authenticated`, `--rule staff` (the default) or
`--rule superuser`. You can also change the `#[rule(..)]` line later (see
[Permissions](permissions.md)).

A new application signs nobody in yet, so nobody is staff, and nobody can
reach the resource. The tool warns you:

```text
books/views.rs: #[rule(staff)], and this application signs nobody in.
Nobody can reach /books until it does (the book, "Authentication"),
or until the rule is another: --rule anyone
```

The warning goes away once `app()` has an `.auth(…)` line or the
[`zeste_auth::Auth`] plugin (see [Authentication](authentication.md) and
[Signing in](signing-in.md)).

## Adding pages {#adding-pages}

A domain's HTML pages are a layer of their own, `pages`, above `api`
(`zeste add pages` is `zeste-add-pages`, [installed](#installing-the-tool)
with the tool):

```bash
zeste add layer catalog pages
zeste add pages catalog Book
```

The first command writes `catalog-pages` (zeste with its feature
`pages`, askama, a first layout `templates/base.html`, `pub fn
pages()`), and gives it to the application: `app()` gets `.with(site())`,
and `site()`, written the first time, merges each domain's pages into
one site (`.merge(catalog_pages::pages())`).

The second writes a [page set](pages/page-sets.md) of the model, served
at `/books` (`--path` another):

| File | Holds |
| --- | --- |
| `src/books/mod.rs` | `BookForm`, the model's input; `BookPages`, the page set (list, detail, create, update, delete); the templates' structs (`#[zeste::template("list.html")]`) and their `ListTemplate`, `DetailTemplate`, `FormTemplate` |
| `src/books/list.html`, `detail.html`, `form.html`, `delete.html` | the templates, beside the Rust, each extending `base.html` |
| `templates/fields.html` | the form's fields, as askama macros, shared by every form (written once) |

and adds `pub mod books;` and `.set::<books::BookPages>()` to
`pages()`. Everyone reads the list and the books (`--rule` another), the
staff writes them. The model derives `serde::Serialize`, so that its
update form is filled from it. `zeste routes` lists the eight pages.

The form's inputs follow the fields' types: a checkbox for a `bool`, a
`date` input for a `Date`, `datetime-local` for a
`DateTime`, `number` for an integer or a float, text for the rest.
A key (`author_id: AuthorId`) is a `<select>` of every author, filled by
`BookEdit`'s `FormTemplate::new`, each shown by its `name`, `title`,
`label` or `code` (a text field of the author's), else by its key; a
key that may be null has a choice of none. Every row is fine for some
hundreds: past that, the code is the start of a select filtered by
another field, or of a typeahead on the API's list. `fields.html` also
has `select_many`, for a many-to-many (with its `unchecked`).

## How the tool edits your files

The tool only adds things. It does not rename and it does not remove: a
rename is a job for your editor, and `zeste make` then asks you whether a
table or a column was renamed.

New files are written from templates compiled into the tool. A file that
already exists is never overwritten: the command stops with an error
instead.

Manifests (`Cargo.toml`) are edited with their comments and their order
kept.

Rust files are edited only in the lists that the tool itself wrote:

- the chain of calls in `app()` (`.models(…)`, `.api(…)`);
- the `vec![…]` that `schema()` returns, and the place before
  `fn schema()` where a new model goes;
- the chain of calls in `api()` (`.resource::<…>()`), and the
  `pub mod` lines of the api crate.

A line is inserted; nothing else in the file is reformatted. When a list
is no longer as the tool wrote it (you rewrote it by hand, for instance
with a call on the same line as `Application::new(…)`), the tool changes nothing in that file. It
prints the line to add, and where, and you add it yourself:

```text
  NOT edited app/src/lib.rs: `.models(…)` is not on a line of its own, as the tool writes it.
  Add it by hand: `.models(loans_models::migrations())` in the chain of `app()`
```

## Checking how the crates depend on each other {#zeste-doctor}

[Organising an application](crates.md) gives rules about which crate may
depend on which. The compiler enforces some of them (crates cannot depend
on each other in a circle), but not all. `zeste doctor` checks the others:

```bash
zeste doctor
```

```text
loans-api depends on catalog-api: an api crate never depends on another (…); what both need goes in a shared crate
1 problem.
```

It reads the project with `cargo metadata`, without building anything,
so it is fast. It reports:

- an api crate that depends on another api crate;
- a crate that depends on a crate of a higher layer: a `models` crate on
  a `shared`, `ops` or `api` crate, a `shared` crate on an `ops` crate,
  and so on;
- a models crate that `app()` does not list (its tables would never be
  migrated), and an api crate that `app()` does not mount; one that is
  out on purpose says it in its manifest, `mounted = false` below
  `[package.metadata.zeste]`;
- a models crate without its `migrations/embedded.rs` (it does not
  compile without it; `zeste make` or `zeste check` writes it);
- a struct that derives [`Model`](api:derive@zeste::Model) and that its crate's `schema()` does not
  list (`Table::of::<…>()`): it would have no table, and no migration;
- a model of another crate's table
  ([`elsewhere`](models/foreign-keys.md#elsewhere)) that the crate's
  domain is not given: nothing would compare it with that table;
- a `zeste` tool and a zeste library of different versions.

It prints `Nothing to report.` and succeeds when all is well, and fails
otherwise, so you can run it in CI. When `app()` is not a chain the tool
can read, it says so and does not check what `app()` mounts.

## Where the project finds zeste

A new project depends on the published crate, at the version of the tool
that wrote it, in the workspace's `Cargo.toml`:

```toml
[workspace.dependencies]
zeste = "0.0.1"
```

zeste's crates are published together, and each version of 0.0 may change
the API: to move to the next one, install its tool, then change this line
(and `zeste-auth`'s, the same version). `zeste doctor` says when the tool
and the project disagree.

To work on zeste itself, `--zeste PATH` depends on a checkout instead, by
the path of its folder, and `--zeste-git URL` on a git repository.

## Reference

### `zeste new PATH`

| Option | Meaning |
| --- | --- |
| `--web axum` or `--web actix` | The web framework. `axum` by default. |
| `--domain NAME` | A first domain, with its `models` and `api` crates. Can be repeated. |
| `--serve zeste` or `--serve own` | Who serves: zeste's `serve` (the default), or a server of the application's own, written in `app/src/serve.rs` (see [The command line](cli.md#serving)). |
| `--zeste PATH` | Depend on a checkout of zeste, by path. By default, on the published crate of the tool's version. |
| `--zeste-git URL` | Depend on zeste by git instead. |
| `--title TITLE` | The title of the application, in its OpenAPI document. By default, the folder's name. |

The folder must not exist, or be empty. At the end, the tool prints the
next commands to run.

### `zeste add`

| Command | Options | Writes | Edits |
| --- | --- | --- | --- |
| `add domain NAME` | `--layers models,shared,ops,api,pages` (default `models,api`) | the crates of the domain; an empty `migrations/embedded.rs` | `app/Cargo.toml`, and one line per `models` or `api` crate in `app()` |
| `add layer DOMAIN LAYER` | | the crate, depending on the layers below it | the manifests of the layers above it; `app()` for a `models` or `api` layer, `site()` for a `pages` layer |
| `add model DOMAIN NAME [field:Type]…` | `--bare` | the model's file, `src/<model>.rs`: the struct, with `id` and the fields given, and its imports (zeste's prelude, `use zeste::db::jiff::…;` for a jiff type named alone, `use crate::…;` for a type of the crate's other files) | `mod`, `pub use` and the `vec!` of `schema()` in `lib.rs`; `jiff` in the manifest for a type written `jiff::…` |
| `add resource DOMAIN MODEL` | `--rule anyone\|authenticated\|staff\|superuser` (default `staff`), `--path PATH`, `--models DOMAIN`, `--bare` | the folder of the resource: `mod.rs`, `serializers.rs`, `filters.rs`, `views.rs` | `pub mod` and the chain of `api()`; the api crate's manifest when the model is another domain's, or its fields need a crate |
| `add pages DOMAIN MODEL` | `--rule anyone\|authenticated\|staff\|superuser` (who reads; default `anyone`), `--path PATH`, `--models DOMAIN`, `--bare` | the page set's module and its templates | `pub mod` and the chain of `pages()`; the model's derive (`serde::Serialize`) and its crate's manifest |

A model's name is in CamelCase, as a Rust type (`Book`, `RailCar`). A
field cannot be called `id`: the tool writes that one.

### `zeste doctor` {#reference-zeste-doctor}

Takes no option. Exits with a failure when it finds a problem.

### Other commands of the tool

| Command | Does |
| --- | --- |
| `zeste inspect` | Writes models from an existing database ([Starting from a database](inspect.md)). |
| `zeste help-app` | The application's list of commands ([The command line](cli.md)). |
| `zeste --help` | The tool's own list of commands. |
| any other command | Run by the application: `zeste migrate` is `cargo run -q -p app -- migrate`. |
