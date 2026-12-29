# zeste-events

A plugin of [zeste](https://crates.io/crates/zeste), a web framework for
people who know Django. The events between an application's processes, by
PostgreSQL's `LISTEN` and `NOTIFY`, pushed to the browser as server-sent
events.

You do not depend on this crate: `zeste` re-exports it as `zeste::events`,
behind its feature.

```toml
zeste = { version = "0.0.1", features = ["events"] }
```

Its chapter in the book: <https://zeste.solidev.net/events.html>.

zeste is young: 0.0.1 is its first publication, and its API will change. The
book: <https://zeste.solidev.net>. The code, and where to report a problem:
<https://github.com/solidev/zeste>.

Licensed under either of
[Apache License 2.0](https://github.com/solidev/zeste/blob/main/LICENSE-APACHE)
or [MIT](https://github.com/solidev/zeste/blob/main/LICENSE-MIT), at your
option.
