# zeste-core

A part of [zeste](https://crates.io/crates/zeste), a web framework for
people who know Django. The core that the facade `zeste` re-exports: the
query, database, HTTP and macro crates together, the application's command
line, the tests' tools, the health checks, the behaviours. **A plugin crate
depends on this one**, not on `zeste`.

An application depends on [`zeste`](https://crates.io/crates/zeste), which
re-exports it, and not on this crate.

In the book: <https://zeste.solidev.net/plugin-crate.html>.

zeste is young: 0.0.1 is its first publication, and its API will change. The
book: <https://zeste.solidev.net>. The code, and where to report a problem:
<https://github.com/solidev/zeste>.

Licensed under either of
[Apache License 2.0](https://github.com/solidev/zeste/blob/main/LICENSE-APACHE)
or [MIT](https://github.com/solidev/zeste/blob/main/LICENSE-MIT), at your
option.
