# zeste-pages

A plugin of [zeste](https://crates.io/crates/zeste), a web framework for
people who know Django. The HTML pages: function pages and page sets
declared from a model, forms, error pages, fragments kept until a table
changes, a site in several languages, and the front end's files.

You do not depend on this crate: `zeste` re-exports it as `zeste::pages`,
behind its feature.

```toml
zeste = { version = "0.0.1", features = ["pages"] }
```

Its chapter in the book: <https://zeste.solidev.net/pages/index.html>.

zeste is young: 0.0.1 is its first publication, and its API will change. The
book: <https://zeste.solidev.net>. The code, and where to report a problem:
<https://github.com/solidev/zeste>.

Licensed under either of
[Apache License 2.0](https://github.com/solidev/zeste/blob/main/LICENSE-APACHE)
or [MIT](https://github.com/solidev/zeste/blob/main/LICENSE-MIT), at your
option.
