# zeste

A web framework for REST APIs and sites on PostgreSQL, in Rust, for people
who know Django and Django REST framework: models, migrations, a typed query
layer, serializers, filters, permissions, resources, HTML pages; on
[axum](https://crates.io/crates/axum) or
[actix-web](https://crates.io/crates/actix-web). An application that builds,
and whose checks pass, fails in production only for what the data decides.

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

The whole of it is
[`examples/hello`](https://github.com/solidev/zeste/tree/main/examples/hello).

## Starting

```bash
cargo install zeste-cli
zeste new library --domain catalog
```

`zeste new` writes a project that builds, passes its checks and serves. Then
read [the tutorial](https://zeste.solidev.net/tutorial/index.html), or
[zeste for Django developers](https://zeste.solidev.net/from-django.html).

This crate is the one an application depends on: it re-exports the others.
Its features turn on a web framework (`axum`, `actix`) and the plugins, none
of which is needed: `audit`, `cache`, `docs`, `embed`, `events`, `health`,
`images`, `jobs`, `mail`, `metrics`, `pages`, `storage`, `translate`,
`xlsx`… ([the list](https://zeste.solidev.net/plugins.html)). Signing in is
a crate of its own, [`zeste-auth`](https://crates.io/crates/zeste-auth).

zeste is young: 0.0.1 is its first publication, and its API will change. The
book: <https://zeste.solidev.net>. The code, and where to report a problem:
<https://github.com/solidev/zeste>.

Licensed under either of
[Apache License 2.0](https://github.com/solidev/zeste/blob/main/LICENSE-APACHE)
or [MIT](https://github.com/solidev/zeste/blob/main/LICENSE-MIT), at your
option.
