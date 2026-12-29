# Lists and details

Most pages of a site show a model: the list of its rows, searched,
filtered, ordered and cut in pages, and the page of one row. A resource
of the API says all that in attributes ([Filters](../filters.md)); a
page written as a function asks for the same pieces by calls, and
gets the same behaviour: the same filtersets, the same `?search=`,
`?ordering=` and `?page=`, the same counts.

## A list: `page.listing(..)` {#listing}

```rust
// crates/zeste/tests/pages_listing.rs
{{#include ../../../crates/zeste/tests/pages_listing.rs:list}}
```

[`page.listing(query)`](api:zeste::pages::PageCall::listing) starts from
the rows the page may show (`Query::<Book>::new()`, or filtered: a
member's own loans), then:

| | What the request may say | As a resource's |
| --- | --- | --- |
| `.filters::<F>()` | the filterset's parameters (`?lent=false`) | `filters = F` |
| `.search(column, Match::…)` | `?search=étranger`: each term in any of the columns | `#[search(..)]` |
| `.order("year", Book::year())` | `?ordering=year`, `?ordering=-year,title` | `#[ordering(by(..))]` |
| `.default_order(&["title"])` | the ordering when the request gives none | `#[ordering(.., default(..))]` |
| `.size(20)`, `.max_size(100)` | `?page=2`, `?page_size=50` | `page_size`, `max_page_size` |
| `.rows().await?` | | |

The columns are the model's (`Book::title()`): a column that does not
exist, or a search on a column that is not text, is a compile error.
Every list ends ordered by the key, so that two pages never share a
row.

`rows()` answers a [`Listed`](api:zeste::pages::Listed), what the
template reads:

| | |
| --- | --- |
| `list.rows` | the page's rows |
| `list.nav` | `page`, `pages`, `count`, `next`, `prev`, `size` (the API's `nav`) |
| `list.search` | the search as sent, for the search box |
| `list.ordering` | the ordering applied (`-year,title`) |
| `list.next_url()`, `list.prev_url()`, `list.page_url(n)` | the links between pages, the request's other parameters kept |
| `list.order_url("year")` | a column heading's link: by year, or the other way when it already is, from the first page |
| `list.problem` | what did not read in the request (`year: Enter a number.`): the list is shown without that filter |
| `list.map(\|row\| …)` | the same page, each row made a line of the template (its URL written) |

Unlike the API, a wrong parameter is not an error: a reader who typed
`?year=soon` sees the list, and the template may say what was left out.

```html
<!-- crates/zeste/tests/library/books.html -->
{{#include ../../../crates/zeste/tests/library/books.html}}
```

## One object: `page.object(..)` {#object}

A detail page names its object by a segment of its path:

```rust
let book = page.object(Query::<Book>::new(), "slug", Book::slug()).await?;
```

[`page.object(query, segment, column)`](api:zeste::pages::PageCall::object)
reads the segment as the column's type, and answers the row of `query`
whose column it is. A segment that does not parse (`/livres/{id}` given
`abc`), or no such row among those `query` may show, is the 404 page.
The key works the same way: `page.object(q, "id", Book::id())`.

## What every page shows: `Common` {#common}

The menu, the signed-in user's name, a basket's count: what Django's
context processors give every template. In zeste it is a type, made
once per request by its [`Common`](api:zeste::pages::Common) impl, and
asked for by the pages that show it:

```rust
// crates/zeste/tests/pages_listing.rs
pub struct Frame { pub title: &'static str }

impl Common for Frame {
    async fn make(_page: &PageCall) -> Result<Frame, PageError> {
        Ok(Frame { title: "La bibliothèque" })
    }
}

let frame: Arc<Frame> = page.common().await?;    // made on the first call
let again: Arc<Frame> = page.common().await?;    // the same
```

The template's struct holds it as a field (`frame: Arc<Frame>`, read
`{{ frame.title }}` in the layout): a template that reads the frame
without a page that gives it is a compile error, not a blank. A
fragment or a template's constructor that asks for it again in the same
request gets the same value.

## Coming from Django

| Django | zeste |
| --- | --- |
| `ListView`, `paginate_by`, `ordering`, `get_queryset` | `page.listing(query).size(..).order(..).default_order(..)` |
| django-filter's `FilterView`, `filterset_class` | `.filters::<F>()` |
| `?search` in an admin's `search_fields` | `.search(column, Match::…)` |
| `page_obj`, `is_paginated`, `page_obj.next_page_number` | `list.nav`, `list.next_url()` |
| `DetailView`, `slug_field`, `get_object_or_404` | `page.object(query, "slug", Book::slug())` |
| context processors | a [`Common`](api:zeste::pages::Common) type, `page.common::<C>()` |
