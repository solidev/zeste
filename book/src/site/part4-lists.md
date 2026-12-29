# Part 4: Search, filters, ordering, pages

A reader asks of a list what a client asks of an API's: a search, a
filter, an order, a page. The page set says them with the same
attributes as a resource ([Filters](../filters.md)):

```rust
// crates/catalog/catalog-pages/src/books/mod.rs
{{#include ../../site-project/steps/part4/crates/catalog/catalog-pages/src/books/mod.rs:filters}}
```

```rust
{{#include ../../site-project/steps/part4/crates/catalog/catalog-pages/src/books/mod.rs:set}}
```

| Said | The reader asks |
| --- | --- |
| `filters = BookFilters` | `?available=true`, `?author=2`: the API's filterset, the same struct an API's resource may name |
| `#[search(Book::title())]` | `?search=dune` |
| `#[ordering(by(title, year), default("title"))]` | `?ordering=-year` |
| `list(.., page_size = 3)` | `?page=2` |

The template reads them back from the [`Listed`](api:zeste::pages::Listed)
it is given: the search as sent, a link per column heading
(`order_url`, the other way when the list is already ordered by it),
the links between pages (`next_url`, `prev_url`), each keeping the
reader's other parameters:

```html
<!-- crates/catalog/catalog-pages/src/books/list.html -->
{{#include ../../site-project/steps/part4/crates/catalog/catalog-pages/src/books/list.html}}
```

```text
{{#include ../../site-project/out/p4-books.txt}}
```

```text
{{#include ../../site-project/out/p4-ordering.txt}}
```

```text
{{#include ../../site-project/out/p4-filter.txt}}
```

A link is written in HTML: its `&` is `&#38;`, which a browser reads
back as `&`.

**A wrong parameter is not an error page.** The API answers `?author=two`
with a 400; a page shows the list without that filter, and says why
(`list.problem`):

```text
{{#include ../../site-project/out/p4-filter-wrong.txt}}
```

The same list written as a function asks for the same pieces by calls:
`page.listing(q).filters::<BookFilters>().search(Book::title(),
Match::Contains).order("year", Book::year()).size(3).rows()`
([Lists and details](../pages/lists.md)).

Next: [members, and who may do what](part5-members.md).
