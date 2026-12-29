# Part 7: Actions

A resource's actions are what its five operations are not: a button
that does one thing. A page set has **pages of its own** for them, as a
resource has `#[actions]`.

## Borrowing a book

```rust
// crates/catalog/catalog-pages/src/books/mod.rs
{{#include ../../site-project/steps/part7/crates/catalog/catalog-pages/src/books/mod.rs:set}}
```

```rust
{{#include ../../site-project/steps/part7/crates/catalog/catalog-pages/src/books/mod.rs:borrow}}
```

- `own_pages` in `#[pages(..)]`, and an `#[own_pages]` block: each
  method marked `#[page(..)]` is a page of the set, named by it
  (`books:borrow`).
- `detail`: below a book's path (`/books/{slug}/borrow`), the book given
  to the method; none, the 404 page.
- Who may: the set's rules, `#[rule(authenticated, actions(borrow))]`.

The book's page shows the button:

```html
<!-- crates/catalog/catalog-pages/src/books/detail.html -->
{{#include ../../site-project/steps/part7/crates/catalog/catalog-pages/src/books/detail.html}}
```

```text
{{#include ../../site-project/out/p7-borrow-anonymous.txt}}
```

Alice signs in and borrows Dune:

```text
{{#include ../../site-project/out/p7-borrow.txt}}
```

```text
{{#include ../../site-project/out/p7-borrowed.txt}}
```

## A form that cannot be flooded

A message to the librarians is a form of no model: its function reads
the fields itself (`page.form()`). It is **throttled**: three an hour
per reader (per address for the anonymous), as an API's
[throttling](../throttling.md).

```rust
// crates/catalog/catalog-pages/src/lib.rs
{{#include ../../site-project/steps/part7/crates/catalog/catalog-pages/src/lib.rs:contact}}
```

```rust
// crates/catalog/catalog-pages/src/contact.rs
{{#include ../../site-project/steps/part7/crates/catalog/catalog-pages/src/contact.rs}}
```

```text
{{#include ../../site-project/out/p7-contact-3.txt}}
```

```text
{{#include ../../site-project/out/p7-contact-4.txt}}
```

Next: [a page kept](part8-kept.md).
