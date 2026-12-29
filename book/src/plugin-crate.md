# A plugin in its own crate

[Plugins](plugins.md) says what a plugin can add to an application. This
page writes one **in a crate of its own**, step by step: the way zeste's
own plugins are written (`zeste-jobs`, `zeste-mail`, `zeste-pages`…), and
the way yours would be, to share between your applications or to
publish.

The plugin of this page is real: it is the crate
`crates/zeste-plugin-example` of zeste's repository, built by `make lint`
and tested by `make test`. Every block below is quoted from it, so the
page cannot drift from the code.

> **Coming from Django:** a plugin crate is a reusable app, a package
> you add to `INSTALLED_APPS` (django-filter, django-storages,
> django-auditlog): its models and migrations, its middleware, its
> management commands, its settings. In zeste the application adds it with
> one line, `.with(Visits::new())`, and turns nothing on by name: the
> compiler links what the application uses.

## What the plugin does

`Visits` counts the calls of the API's resources and keeps a row per
call in a table of its own. It shows each piece a plugin may have:

| Piece | Here | Django's counterpart |
| --- | --- | --- |
| a column type of its own | `Money`, cents in a `bigint` | a custom `Field` |
| a model, a domain, migrations | `Visit`, the domain `visits` | the app's `models.py`, `migrations/` |
| settings, typed | `Visits::new().skip::<Quiet>()` | a setting naming a view |
| a resource's option | `#[resource(options(visits = false))]` | an attribute on a view class |
| a hook around every call | `Keep` | a middleware |
| a service | `Count`, the calls counted | a module-level object |
| a route | `GET /visits/count` | the app's `urls.py` |
| a command | `visits-prune` | a management command |
| what a test reads | `t.visits()` | a test helper of the app |

## The crate's layout

```text
crates/zeste-plugin-example/
├── Cargo.toml
├── migrations/            # what `zeste make` writes: the domain's migrations
│   ├── 0001_initial.sql
│   ├── 0001_initial.state.json
│   └── embedded.rs
├── examples/app.rs        # an application of development: makes the migrations
├── src/
│   ├── lib.rs             # `extern crate zeste_core as zeste;`, the modules
│   ├── money.rs           # the column type
│   ├── model.rs           # the model, its domain
│   ├── plugin.rs          # the settings, `install`, the hook, the command
│   └── testing.rs         # `t.visits()`
└── tests/visits.rs        # the plugin in an application
```

Small files, one subject each, as zeste's own crates are.

## Its dependencies

```toml
# crates/zeste-plugin-example/Cargo.toml
{{#include ../../crates/zeste-plugin-example/Cargo.toml:dependencies}}
```

- **`zeste-core`, not `zeste`.** `zeste` is the facade an application
  depends on: it re-exports zeste's crates and the plugin crates, each
  behind its feature (`zeste::jobs` is the crate `zeste-jobs`). A plugin
  crate that depended on `zeste` would make a cycle, which Cargo refuses,
  optional dependencies included. `zeste-core` is everything `zeste`
  re-exports but the plugins: `zeste::api`, `zeste::db`, `zeste::query`,
  `zeste::prelude`, the derives.
- Its **tests and its example are an application's**: they depend on the
  facade, `zeste`, as a dev-dependency, as your application does.
- A **feature `testing`** keeps what tests read (`t.visits()`) out of a
  build for production, as zeste's `testing` feature does.

## The line every plugin crate starts with

```rust
// crates/zeste-plugin-example/src/lib.rs
{{#include ../../crates/zeste-plugin-example/src/lib.rs:extern}}
```

The derives (`#[derive(Model)]`, `#[derive(Resource)]`,
`#[zeste::serializer]`) write paths that start with `::zeste::…`: in an
application, the facade. In a crate that depends on `zeste-core` there is
no `zeste`, and the derives' code would not compile. This line gives
`zeste-core` the name `zeste` in the crate: the derives work, and the
plugin's own code reads as an application's (`zeste::api::Plugin`,
`zeste::prelude::*`).

## A column type of its own

```rust
// crates/zeste-plugin-example/src/money.rs
{{#include ../../crates/zeste-plugin-example/src/money.rs:money}}
```

A type of a column says, by two traits, how it travels, and needs no
dependency of its own for them (zeste re-exports the driver's):

| Trait | Says |
| --- | --- |
| [`ToValue`](api:zeste::query::ToValue) | how it is sent to the database, in an insert, an update or a comparison (`spent > $1`): a [`Value`](api:zeste::query::Value), here an `Int` |
| [`FromSql`](api:zeste::db::FromSql) | how it is read from a row: the driver's own reading of an `i64`, then a `Money` |
| `Default`, `Debug`, `Clone` | the model derives them; a row read partially fills the columns it did not read with their default |

Its **SQL type** is said on each field of a model, `#[column(sql =
"bigint")]` (below): the model derive reads a column's type from its
Rust type's name (`i64`, `Date`…), and does not know this one. (A
trait read by the derive, said once by the type, is in zeste's TODO.) For
a type of your application rather than of a plugin, the same, and
`TextChoices` for a text among a few values: [Types of your
own](models/custom-types.md).

## Its model, its domain, its migrations

```rust
// crates/zeste-plugin-example/src/model.rs
{{#include ../../crates/zeste-plugin-example/src/model.rs:model}}
```

The plugin's tables are a **domain of its own**, as an application's
domain is ([Organising an application](crates.md)): `domain!` names it
and lists its tables, and reads its migrations from the crate's
`migrations/` folder, built into the binary. The plugin gives the domain
when it is installed (`setup.models(migrations())`, below): `zeste
migrate` then applies its migrations with the application's, and `zeste
check` says when they are missing.

**Who writes the migrations?** `zeste make`, in an application that
installs the plugin. The crate has one for that, an example:

```rust
// crates/zeste-plugin-example/examples/app.rs
{{#include ../../crates/zeste-plugin-example/examples/app.rs:app}}
```

```console
$ cargo run -p zeste-plugin-example --example app -- make
visits 0001_initial
    create visits_visit
```

`make` writes into the folder the domain names: the crate's own
(`CARGO_MANIFEST_DIR`). Commit them with the crate. An application that
uses the plugin from its version on crates.io has them built in, and
`zeste make` there finds nothing to write for the domain. Change the
model, run `make` again in the example, and the next version brings the
new migration.

Start a new crate with an empty index, `migrations/embedded.rs`
holding `(&[], "")`: `domain!` includes it before `make` has written
anything.

The crate's type works in queries as `i64` would:

```rust
{{#include ../../crates/zeste-plugin-example/src/model.rs:query}}
```

## Its settings: typed, checked by the build

```rust
// crates/zeste-plugin-example/src/plugin.rs
{{#include ../../crates/zeste-plugin-example/src/plugin.rs:settings}}
```

The application builds the plugin, then gives it: `.with(Visits::new()
.skip::<Quiet>())`. A setting about a resource takes the resource's type,
bounded by **`zeste::api::Host`** (a resource or a view): a model, or any
other type, is refused when the code compiles:

```text
error[E0277]: `Station` is not a resource, nor a view: it hosts no actions
```

The hook finds the call's resource by its `TypeId`
(`call.served.type_id()`). Why not a trait the resource implements
(`impl Visited for Quiet`)? The plugin sees the resource behind a
`dyn` object: Rust cannot ask whether a type implements a trait without
naming the type, so the setting lives in the plugin, which names it.

## Installing: what it adds to the application

```rust
{{#include ../../crates/zeste-plugin-example/src/plugin.rs:install}}
```

`install` runs once, when the application is built (`.with(..)`), and
says everything the plugin adds, through
[`Setup`](plugins.md#reference):

- **`option`**: the resources may say `options(visits = false)`. `zeste
  check` holds every resource's options to what the installed plugins
  declare: an unknown name, or a value of another kind, is a problem it
  says, with the resource. The option is read at run time
  (`call.option("visits")`, below): a value a deployment may change.
- **`models`**: the domain above.
- **`service`**: a value the requests share, found by its type
  (`call.state.services.get::<Count>()`, `ctx.service::<Count>()` in a
  resource's code):

```rust
{{#include ../../crates/zeste-plugin-example/src/plugin.rs:service}}
```

- **`around`**: the hook, below.
- **`route`**: `GET /visits/count`, served by axum and actix-web alike,
  listed by `zeste routes`.
- **`command`**: `visits-prune`, a command of the application's line
  (`zeste visits-prune`), listed by `zeste help` under "the plugins'".
- **`on_test`**: what the plugin changes of the state a test serves
  with (`zeste::testing::Test` runs it). Here a count of the test's own:
  tests running together do not see each other's calls.

## The hook around every call

```rust
{{#include ../../crates/zeste-plugin-example/src/plugin.rs:hook}}
```

`next.run(call)` runs the other hooks, then the resource: what comes
before it runs before the resource (refuse a call, answer from a cache),
what comes after it sees the answer (count, log, add a header). The
application's setting is read first, then the resource's option, then
the plugin's default: the order zeste's own plugins follow (the [audit
log](audit.md), the [cache](cache.md)).

A hook that writes (here, the visit's row) does not refuse the call
when the write fails: it logs, through `tracing`, as zeste does
([Logging](logging.md)).

## Its command

```rust
{{#include ../../crates/zeste-plugin-example/src/plugin.rs:command}}
```

A command receives the application and its arguments
(`cmd.app`, `cmd.args`), and connects to the database when it asks
(`cmd.db()?`, the `--database` option or `DATABASE_URL`). Its error is
anything `?` converts.

## What a test reads of it

```rust
// crates/zeste-plugin-example/src/testing.rs
{{#include ../../crates/zeste-plugin-example/src/testing.rs:testing}}
```

A plugin adds methods to zeste's `Test` by a trait of its own, behind
its `testing` feature. A test imports it (`use
zeste_plugin_example::VisitsTest`). zeste's own plugins do the same
(`t.mail()` is `zeste::mail::MailTest`, `t.jobs()` is
`zeste::jobs::JobsTest`); the facade names theirs in
`zeste::testing::__plugins`, so that `#[zeste::test]` brings them into the
test's body without an import.

## The plugin in an application: its test

```rust
// crates/zeste-plugin-example/tests/visits.rs
{{#include ../../crates/zeste-plugin-example/tests/visits.rs:test}}
```

The test is an application's: three resources, the plugin installed with
a setting, requests through the tests' client, then what the plugin kept,
read by `t.visits()` and by a query of its model. `fresh_schema` applies
the application's migrations, the plugin's among them.

## When the plugin uses another one

A plugin often works with another: mail sent by a job, the images' copies
served by the storage. Two ways keep the crates apart:

- **An optional dependency, behind a feature.** `zeste-mail` has a
  feature `jobs`: with it, it depends on `zeste-jobs` and gives
  `SendMail`, the job that sends a queued message. In zeste's workspace,
  the facade turns it on when both plugins are
  (`jobs = ["dep:zeste-jobs", "zeste-mail?/jobs"]`, Cargo's `?`: only if
  `zeste-mail` is there).
- **A trait of the plugin that is used.** The storage answers files it
  does not store (the images' resized copies) through its trait
  `zeste::storage::Copies`, which `zeste::images::Sizes` implements;
  `Storage::sizes(..)` takes any `Copies`. So `zeste-storage` does not
  know `zeste-images`, and another plugin could give copies of its own (a
  PDF's thumbnail).

## In zeste's workspace, or apart

**Apart** (your own crate, or published): the application depends on
it beside `zeste`, as on [`zeste-auth`](signing-in.md):

```toml
[dependencies]
zeste = { version = "…", features = ["…"] }
zeste-plugin-example = { version = "…" }

[dev-dependencies]
zeste-plugin-example = { version = "…", features = ["testing"] }
```

**In zeste's workspace** (a plugin of zeste's own): the facade names the
crate as an optional dependency, a feature turns it on, and it is
re-exported under zeste's name for it:

```toml
# crates/zeste/Cargo.toml
[features]
audit = ["dep:zeste-audit"]

[dependencies]
zeste-audit = { path = "../zeste-audit", optional = true }
```

```rust
// crates/zeste/src/lib.rs
#[cfg(feature = "audit")]
#[doc(inline)]
pub use zeste_audit as audit;
```

So an application writes `zeste::audit::Audit` whether the plugin is in
`zeste-core` or in its own crate. Its chapter in this book says its crate
beside its feature; its compile errors are frozen with zeste's
(`tests/errors.rs` reads the crate's `*_checks.rs`).

## Checklist

- [ ] The crate depends on `zeste-core` (features it needs), its tests
      and examples on `zeste`.
- [ ] `extern crate zeste_core as zeste;` at its root.
- [ ] Its tables in a domain of its own (`domain!`), its migrations made
      by `make` in an example application, committed.
- [ ] Its settings typed (`R: Host` for a resource), a resource's option
      declared by `setup.option(..)`.
- [ ] Its methods on a test behind a feature `testing`, its state for a
      test by `setup.on_test(..)`.
- [ ] A test of the plugin in an application, on PostgreSQL.
- [ ] Its commands for development given by feature, without `.with(..)`
      ([Commands and tools of your own](plugin-commands.md)).
