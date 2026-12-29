# zeste-translate

A plugin of [zeste](https://crates.io/crates/zeste), a web framework for
people who know Django. The translations: `tr!` and `#[derive(Translate)]`,
whose catalogues (`locale/<code>.po`) are read and checked when the code
compiles, and the command `zeste messages` that keeps them up to the code.

You do not depend on this crate: `zeste` re-exports it as
`zeste::translate`, behind its feature.

```toml
zeste = { version = "0.0.1", features = ["translate"] }
```

Its chapter in the book: <https://zeste.solidev.net/translations.html>.

zeste is young: 0.0.1 is its first publication, and its API will change. The
book: <https://zeste.solidev.net>. The code, and where to report a problem:
<https://github.com/solidev/zeste>.

Licensed under either of
[Apache License 2.0](https://github.com/solidev/zeste/blob/main/LICENSE-APACHE)
or [MIT](https://github.com/solidev/zeste/blob/main/LICENSE-MIT), at your
option.
