# Part 10: Tests

The site is tested as the API is ([Testing](../testing.md)): the
application on a database of its own, a client that makes requests
without a server, a user given to it.

```rust
// app/tests/site.rs
{{#include ../../site-project/steps/part10/app/tests/site.rs:test}}
```

```text
{{#include ../../site-project/out/p10-test.txt}}
```

And what the checks promise, before a deployment:

```text
{{#include ../../site-project/out/p10-check.txt}}
```

## What is checked, and when

| Mistake | Found |
| --- | --- |
| a template that names what its page does not give | `cargo build` (askama) |
| a template that is not of its page (`BookList` given to `detail`) | `cargo build` |
| a page set without a rule, a rule naming a page it does not have | `cargo build` |
| an ordering, a search, a lookup that is not a column | `cargo build` |
| forms without the input that reads them | `cargo build` |
| two pages of one path, a page the API hides, a sign-in page that is not a page | `zeste check` |
| a link to a page that does not exist | a warning in the log, and the link is `#` |
| what the data decides (a slug no book has) | the 404 page |

## Where to go after

- [11. Two languages](part11-languages.md): the same site in English
  and French, its texts from `.po` files.

- [Pages](../pages/index.md), the reference: each piece in full,
  beside its counterpart in the API.
- [Templates](../pages/templates.md): askama's language in full.
- [Languages](../pages/languages.md): the same site in two languages, a
  path per language.
- [Error pages](../pages/errors.md): the 404 and 500 pages in the
  site's layout.
