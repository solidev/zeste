# Part 2: The catalogue as functions

Django's tutorial writes its views by hand first (part 3), then the
same views as generic views (part 4). So does this one: the list of the
books and a page per book, as functions, then as a page set.

```rust
// crates/catalog/catalog-pages/src/lib.rs
{{#include ../../site-project/steps/part2/crates/catalog/catalog-pages/src/lib.rs:12:}}
```

`books/{slug}` has a **segment**: the handler reads it. The pages link
to each other by their names (`page.url("book", ..)`), never by a path
written twice.

```rust
// crates/catalog/catalog-pages/src/catalogue/mod.rs
{{#include ../../site-project/steps/part2/crates/catalog/catalog-pages/src/catalogue/mod.rs}}
```

- [`page.listing(query)`](api:zeste::pages::PageCall::listing) reads a
  list as a resource does: its ordering, its page; `rows()` answers the
  rows and where they sit (`list.nav`), and `map` makes each a line of
  the template.
- [`page.object(query, "slug", Book::slug())`](api:zeste::pages::PageCall::object)
  reads the segment as the column's type and finds the book; none is the
  404 page. `?` turns a database's error into the 500 page.

```html
<!-- crates/catalog/catalog-pages/src/catalogue/books.html -->
{{#include ../../site-project/steps/part2/crates/catalog/catalog-pages/src/catalogue/books.html}}
```

```text
{{#include ../../site-project/out/p2-books.txt}}
```

A title with a quote is escaped (`L&#39;Étranger`): askama escapes
what it writes in HTML.

```text
{{#include ../../site-project/out/p2-book.txt}}
```

```text
{{#include ../../site-project/out/p2-book-missing.txt}}
```

A page has one address: the same path with a `/` at its end is moved to
it, so that a search engine does not count the page twice:

```text
{{#include ../../site-project/out/p2-book-slash.txt}}
```

Two functions, fifty lines: fine for two pages. A site of many models
writes the same list, detail and forms for each; the next part declares
them.

Next: [the catalogue as a page set](part3-page-set.md).
