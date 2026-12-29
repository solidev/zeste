# zeste-diagram

A plugin of [zeste](https://crates.io/crates/zeste), a web framework for
people who know Django. The diagrams of an application's models (D2,
Mermaid, Graphviz, PlantUML), and the command `zeste diagram` that writes
them.

You do not depend on this crate: `zeste` re-exports it as `zeste::diagram`,
behind its feature.

```toml
zeste = { version = "0.0.1", features = ["diagram"] }
```

Its chapter in the book: <https://zeste.solidev.net/cli.html>.

zeste is young: 0.0.1 is its first publication, and its API will change. The
book: <https://zeste.solidev.net>. The code, and where to report a problem:
<https://github.com/solidev/zeste>.

Licensed under either of
[Apache License 2.0](https://github.com/solidev/zeste/blob/main/LICENSE-APACHE)
or [MIT](https://github.com/solidev/zeste/blob/main/LICENSE-MIT), at your
option.
