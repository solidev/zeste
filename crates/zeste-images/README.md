# zeste-images

A plugin of [zeste](https://crates.io/crates/zeste), a web framework for
people who know Django. The images: their size read when they are uploaded,
galleries and logos on a model, and resized copies made when they are first
asked for.

You do not depend on this crate: `zeste` re-exports it as `zeste::images`,
behind its feature.

```toml
zeste = { version = "0.0.2", features = ["images"] }
```

Its chapter in the book: <https://zeste.solidev.net/images.html>.

zeste is young, and its API will change until 0.1.0. The
book: <https://zeste.solidev.net>. The code, and where to report a problem:
<https://github.com/solidev/zeste>.

Licensed under either of
[Apache License 2.0](https://github.com/solidev/zeste/blob/main/LICENSE-APACHE)
or [MIT](https://github.com/solidev/zeste/blob/main/LICENSE-MIT), at your
option.
