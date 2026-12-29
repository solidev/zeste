# zeste-cli

The command-line tool of [zeste](https://crates.io/crates/zeste), a web
framework for people who know Django: it creates a project, a domain, a
model, a resource, starts from an existing database, and runs the
application's own commands.

```bash
cargo install zeste-cli
zeste new library --domain catalog
```

It installs `zeste`, and `cargo-zeste` for `cargo zeste …`. It is also a
library, for tools that write a zeste project (`zeste-pages-cli` is one).

Its chapter in the book: <https://zeste.solidev.net/starting.html>.

zeste is young: 0.0.1 is its first publication, and its API will change. The
book: <https://zeste.solidev.net>. The code, and where to report a problem:
<https://github.com/solidev/zeste>.

Licensed under either of
[Apache License 2.0](https://github.com/solidev/zeste/blob/main/LICENSE-APACHE)
or [MIT](https://github.com/solidev/zeste/blob/main/LICENSE-MIT), at your
option.
