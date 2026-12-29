# zeste-query

A part of [zeste](https://crates.io/crates/zeste), a web framework for
people who know Django. The query layer: typed columns and paths, the
algebra of conditions, joins found from the paths, and the SQL they render
to. It holds no database driver: `zeste-db` runs what it writes.

An application depends on [`zeste`](https://crates.io/crates/zeste), which
re-exports it, and not on this crate.

In the book: <https://zeste.solidev.net/queries/index.html>.

zeste is young: 0.0.1 is its first publication, and its API will change. The
book: <https://zeste.solidev.net>. The code, and where to report a problem:
<https://github.com/solidev/zeste>.

Licensed under either of
[Apache License 2.0](https://github.com/solidev/zeste/blob/main/LICENSE-APACHE)
or [MIT](https://github.com/solidev/zeste/blob/main/LICENSE-MIT), at your
option.
