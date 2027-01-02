# zeste

A web framework for REST APIs and sites on PostgreSQL, in Rust, for people
who know Django and Django REST framework: models, migrations, a typed
query layer, serializers, filters, permissions, resources, HTML pages; on
axum or actix-web. Its aim: an application that builds, and whose checks
pass, fails in production only for what the data decides ([What zeste
checks, and when](book/src/contract.md)).

**0.0.2: early.** The API will change until 0.1.0
([the release notes](https://zeste.solidev.net/release-notes.html)).

```rust
/// A station.
#[derive(Debug, Clone, Model)]
#[model(table = "hello_station")]
pub struct Station {
    pub id: StationId,
    #[column(max_length = 200)]
    pub name: String,
    #[column(max_length = 100)]
    pub city: String,
}

/// A station as it goes out: every column.
#[zeste::serializer(model = Station, fields = all, mandatory(id))]
pub struct StationOut;

/// What a client sends: the key is the database's.
#[zeste::input(model = Station, fields = all)]
pub struct StationIn;

/// `GET` and `POST /stations`; `GET`, `PUT`, `PATCH`, `DELETE /stations/{id}`.
#[derive(Resource)]
#[resource(model = Station, path = "stations", out = StationOut, input = StationIn, delete)]
#[rule(anyone)]
#[search(Station::name())]
#[ordering(by(id, name), default("name"))]
pub struct StationResource;
```

This is [`examples/hello`](examples/hello): the model, its migration, its
API, and the command line that migrates, checks and serves.

- **The book**: <https://zeste.solidev.net>. Start with [the
  tutorial](https://zeste.solidev.net/tutorial/index.html), or with [zeste
  for Django developers](https://zeste.solidev.net/from-django.html), which
  maps the Django and DRF names to zeste's.
- **The API**: <https://docs.rs/zeste>.
- **A problem, a question**: <https://github.com/solidev/zeste/issues>.
- **What is missing**: [TODO.md](TODO.md). **What changed**:
  [the release notes](https://zeste.solidev.net/release-notes.html), and the
  commits in [CHANGELOG.md](CHANGELOG.md).

## Starting an application

```bash
cargo install zeste-cli                  # the `zeste` tool
cargo install zeste-pages-cli            # `zeste add pages`, for a site
zeste new library --domain catalog
```

Or from a database that exists, through a plan to read and correct:

```bash
zeste inspect postgres://… > inspect.toml
zeste inspect --apply inspect.toml --new project
```

See [Starting a project](book/src/starting.md) and [Starting from a
database](book/src/inspect.md). You need Rust 1.95 or later, and
PostgreSQL.

### With a coding agent

An application written with a coding agent (Claude Code, Codex, Cursor…)
gives it [book/agents/AGENTS.md](book/agents/AGENTS.md): the rules and the
canonical code of a zeste application, its snippets checked against the
code they come from. The book publishes it with `llms.txt` and
`llms-full.txt`, the whole book in one file ([Using zeste with coding
agents](book/src/agents.md)).

## What is here

| | |
| --- | --- |
| `crates/zeste` | what an application depends on: it re-exports the others, and the plugins, each behind its feature |
| `crates/zeste-auth` | signing in: tokens, passwords, reset, activation, sign-in codes, on the application's own user model; Django's formats |
| `crates/zeste-cli`, `crates/zeste-pages-cli` | the `zeste` tool: `zeste new`, `zeste add …`, `zeste inspect`, `zeste doctor`, and the application's commands; `zeste add pages` |
| `crates/zeste-query` | the query layer, without any database driver |
| `crates/zeste-db` | PostgreSQL: running queries, migrations, replicas, reading a database's schema |
| `crates/zeste-api` | resources, serializers, permissions, OpenAPI, the two web adapters, the plugins' API |
| `crates/zeste-macros`, `crates/zeste-po` | the derives; the translation catalogues they read |
| `crates/zeste-core` | these together, the application's command line, the tests' tools: what a plugin depends on |
| `crates/zeste-…` | the plugins: `audit`, `cache`, `diagram`, `django`, `docs`, `embed`, `events`, `images`, `jobs`, `mail`, `metrics`, `pages`, `storage`, `translate` |
| `examples/` | five small applications, one subject each: the least, an API, queries, a site, the plugins ([their list](examples/README.md)) |
| `sample/` | the railway: a larger application, and the tests on PostgreSQL |
| `book/` | the book, an mdbook; `make book-serve` serves it |

## Contributing

Issues and pull requests are welcome on GitHub. [Working on
zeste](book/src/contributing.md) says how the code is written and checked:

```bash
make db                  # docker compose up -d: PostgreSQL, Redis, S3 and a mail server for the tests
make lint                # before a commit: formatting, clippy, the documentation, the sample's checks
make test                # every test
```

`make help` lists the rest. Unless you say otherwise, what you contribute
is licensed as below, without other terms.

## Licence

Either of [Apache License 2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), at
your option.
