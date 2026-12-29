# zeste-docs

A plugin of [zeste](https://crates.io/crates/zeste), a web framework for
people who know Django. The API's documentation, served: the OpenAPI
document, holding what each user may call, and a page that shows it. The
page loads [Scalar](https://scalar.com) from a CDN (jsDelivr), at a pinned
version checked by its hash; its address can be changed.

You do not depend on this crate: `zeste` re-exports it as `zeste::docs`,
behind its feature.

```toml
zeste = { version = "0.0.1", features = ["docs"] }
```

Its chapter in the book: <https://zeste.solidev.net/docs.html>.

zeste is young: 0.0.1 is its first publication, and its API will change. The
book: <https://zeste.solidev.net>. The code, and where to report a problem:
<https://github.com/solidev/zeste>.

Licensed under either of
[Apache License 2.0](https://github.com/solidev/zeste/blob/main/LICENSE-APACHE)
or [MIT](https://github.com/solidev/zeste/blob/main/LICENSE-MIT), at your
option.
