# zeste-table

A plugin of [zeste](https://crates.io/crates/zeste), a web framework for
people who know Django. A table that an editor composes in a page (header
rows, merged cells, a text per language), kept in a JSON column: checked as
it is read, rendered to HTML, cut, walked. Not a database's table.

You do not depend on this crate: `zeste` re-exports it as `zeste::table`,
behind its feature.

```toml
zeste = { version = "0.0.1", features = ["table"] }
```

Its chapter in the book: <https://zeste.solidev.net/models/tables.html>.

zeste is young: 0.0.1 is its first publication, and its API will change. The
book: <https://zeste.solidev.net>. The code, and where to report a problem:
<https://github.com/solidev/zeste>.

Licensed under either of
[Apache License 2.0](https://github.com/solidev/zeste/blob/main/LICENSE-APACHE)
or [MIT](https://github.com/solidev/zeste/blob/main/LICENSE-MIT), at your
option.
