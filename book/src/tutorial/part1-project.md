# Part 1: Creating a project

In Django, you start with `django-admin startproject` and then
`manage.py startapp`. In zeste, one command does both: `zeste new`.

## Installing the `zeste` tool

From crates.io:

```bash
cargo install zeste-cli
```

This installs two programs, `zeste` and `cargo-zeste`, so `zeste …` and
`cargo zeste …` do the same thing. Check that it works:

```bash
zeste --help
```

## Creating the project

```bash
zeste new library --domain catalog
```

`library` is the name of the project. `--domain catalog` creates a first
*domain* called `catalog`.

A **domain** is the zeste word for a part of your application that holds
related models and endpoints: what Django calls an *app*. Our library
will have two domains: `catalog` (authors and books) and, later,
`lending` (who borrowed what).

The tool prints what it writes:

```text
project library
  wrote library/Cargo.toml
  wrote library/docker-compose.yml
  wrote library/.env.example
  wrote library/.env
  wrote library/.gitignore
  wrote library/README.md
  wrote library/app/Cargo.toml
  wrote library/app/src/lib.rs
  wrote library/app/src/main.rs
  wrote library/app/tests/schema.rs
domain catalog
  wrote library/crates/catalog/catalog-models/Cargo.toml
  wrote library/crates/catalog/catalog-models/src/lib.rs
  wrote library/crates/catalog/catalog-models/migrations/embedded.rs
  …
  wrote library/crates/catalog/catalog-api/Cargo.toml
  wrote library/crates/catalog/catalog-api/src/lib.rs
  …
```

## What is in it

```text
library/
  Cargo.toml              the Cargo workspace
  docker-compose.yml      a PostgreSQL server for development
  .env                    DATABASE_URL, BIND, ZESTE_TEST_DATABASE_URL
  app/
    src/lib.rs            app(): the application, described once
    src/main.rs           the command line (like manage.py)
    tests/schema.rs       two tests: the checks of `zeste check`, and the
                          migrations applied to a database
  crates/
    catalog/
      catalog-models/     the models of the domain, and its migrations
      catalog-api/        the resources (endpoints) of the domain
```

A few things are different from a Django project.

**A domain is several crates.** Each domain is split into *layers*, one
Rust crate per layer: `catalog-models` holds the models,
`catalog-api` the HTTP endpoints. Rust compiles a crate as a whole, so
small crates mean that a change recompiles only a small part of the
project. It also keeps the models free of any HTTP code. You can read the
full reasons in [Organising an application](../crates.md); for now,
remember that **models go in `-models`, endpoints in `-api`**.

**The application is a value.** Open `app/src/lib.rs`:

```rust
// app/src/lib.rs
{{#include ../../tutorial-project/out/generated/p1/app/src/lib.rs:9:}}
```

This function is the equivalent of Django's `INSTALLED_APPS` and
`ROOT_URLCONF` together. Every domain gives its models (`.models(..)`)
and its endpoints (`.api(..)`). Everything zeste does — creating tables,
serving routes, writing the OpenAPI document — starts from this value.
The `zeste` tool adds a line here each time you add a domain.

**`main.rs` is one line.** Open `app/src/main.rs`:

```rust
// app/src/main.rs
{{#include ../../tutorial-project/out/generated/p1/app/src/main.rs:3:}}
```

The commands of your application (`migrate`, `serve`, …) are zeste's,
like the commands of `manage.py` are Django's. You will add a command of
your own in [part 5](part5-users.md).

## Starting the database

The project comes with a `docker-compose.yml` for PostgreSQL, and its
`.env` points to it:

```bash
cd library
docker compose up -d
```

```text
# .env
# Read by the `zeste` tool and given to the application as environment.
DATABASE_URL=postgres://library:library@127.0.0.1:5432/library
BIND=127.0.0.1:8080
# The tests on PostgreSQL, in schemas of their own. `cargo test` reads
# it from here. Without it they fail; ZESTE_TEST_SKIP_DATABASE=1 skips them.
ZESTE_TEST_DATABASE_URL=postgres://library:library@127.0.0.1:5432/library
```

If you already run a PostgreSQL server on port 5432, change the port in
both files, or point `DATABASE_URL` to a database of your own server.

The `zeste` tool reads `.env` and passes it to your application as
environment variables. `cargo test` reads only `ZESTE_TEST_DATABASE_URL`
from it, and plain `cargo run` reads nothing: remember this when you get
to the tests.

## The first run

```bash
zeste check
zeste migrate
zeste serve
```

- `zeste check` compiles the application and checks that the models and
  the migrations agree. The first time, compiling takes a few minutes.
  It needs no database: it reads the application as it is compiled.

  ```text
  Every model has its migration.
  ```

- `zeste migrate` applies the migrations. There are none yet, but it
  creates the table where zeste records what it has applied:

  ```text
  Nothing to apply.
  ```

- `zeste serve` starts the server:

```text
Library (axum) listening on http://127.0.0.1:8080
```

The server is built on **axum** by default. `zeste new --web actix`
builds it on **actix-web** instead; your own code is the same with both.

There is nothing to see yet: the application has no endpoint. Stop the
server with `Ctrl-C`, and let's describe some data.

## What zeste promises, and what you do

zeste promises that a mistake in your code is found **before production**.
A mistake is found at one of two moments:

- **when the code compiles** (`cargo build`, or any `zeste` command, which
  compiles first): a field name misspelt in an attribute, an action that
  does not exist, a value of the wrong type;
- **when the checks run**: `zeste check`, and the tests that `zeste new`
  wrote in `app/tests/schema.rs`. They find what the compiler cannot,
  such as a model changed without its migration.

Your part is to run them: `cargo build`, `zeste check`, and `cargo test`
with a database. When they pass, an error in production comes from the
*data* (a value already taken, a row that is not there, what a client
sends), or it is a bug of zeste. zeste does not run the checks for you: a
server starts even when a check would fail. [Part 6](part6-actions-tests.md)
comes back to this, with the checks of a database.

The tutorial shows, at each step, which of the two finds a mistake.

> **Coming from Django:** there is no `settings.py`. The configuration
> that changes between machines (the database, the address to listen on,
> secrets) comes from environment variables. Everything else is Rust
> code, in `app()`, checked by the compiler.

Next: [Part 2: Models and migrations](part2-models.md).
