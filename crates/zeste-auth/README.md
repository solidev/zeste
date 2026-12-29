# zeste-auth

Signing in for applications written with
[zeste](https://crates.io/crates/zeste), a web framework for people who know
Django: tokens and cookies, passwords and their reset, sign-up, activation,
sign-in codes, personal tokens, on the application's own user model. It
reads and writes Django's formats, so that both can sign the same users in
while an application moves.

The one crate to add beside `zeste`, of the same version:

```toml
zeste = { version = "0.0.1", features = ["axum"] }
zeste-auth = "0.0.1"
```

Its chapter in the book: <https://zeste.solidev.net/signing-in.html>.

zeste is young: 0.0.1 is its first publication, and its API will change. The
book: <https://zeste.solidev.net>. The code, and where to report a problem:
<https://github.com/solidev/zeste>.

Licensed under either of
[Apache License 2.0](https://github.com/solidev/zeste/blob/main/LICENSE-APACHE)
or [MIT](https://github.com/solidev/zeste/blob/main/LICENSE-MIT), at your
option.
