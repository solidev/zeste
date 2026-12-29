# Part 4: Lists: filters, search, ordering, pages

A list endpoint is rarely read whole. Clients filter it, search it, sort
it and read it page by page. In DRF you would add `django-filter`, a
`SearchFilter`, an `OrderingFilter` and a pagination class. In zeste the
four are part of the resource.

Before filtering, the books get one more field: a status.

## A field of choices

A book is on the shelves, or it has been withdrawn from the catalogue. In
Django you would write a `models.TextChoices` and a `CharField` with
`choices=`. In zeste it is the same idea: an `enum` with
[`#[derive(TextChoices)]`](api:derive@zeste::TextChoices), whose variants each say their value and their
label. Add it beside the book, in its file, with the new field:

```rust
// crates/catalog/catalog-models/src/book.rs
/// Where a book is: on the shelves, or taken out of the catalogue.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, TextChoices)]
pub enum BookStatus {
    #[default]
    #[choice("available", "Available")]
    Available,
    #[choice("withdrawn", "Withdrawn")]
    Withdrawn,
}

/// A book of the library.
#[derive(Debug, Clone, Model)]
#[model(table = "catalog_book")]
pub struct Book {
    // … id, title, year, author_id as before …
    #[column(max_length = 10, db_default = "'available'")]
    pub status: BookStatus,
}
```

The column is a text (`max_length = 10`) that holds the value of a
variant, and its default in the database is `'available'`. Everything
else follows from the enum: the JSON reads and writes the values, the
OpenAPI document lists them, and the queries compare the column with a
`BookStatus`, not with a string.

The model has changed, and there is no migration for it yet. `zeste
check` says so:

```text
catalog: add catalog_book.status
error: configuration: migrations: the models have changes without a migration
```

So does `cargo test`, which runs the same check. Write the migration:

```bash
zeste make --name book_status
zeste migrate
```

```text
catalog 0002_book_status
    add catalog_book.status
```

```sql
-- crates/catalog/catalog-models/migrations/0002_book_status.sql
-- zeste migration: catalog 0002_book_status

-- add catalog_book.status
ALTER TABLE "catalog_book" ADD COLUMN "status" character varying(10) NOT NULL DEFAULT 'available';
```

The books already in the table get the default. The serializers need
nothing more: `fields = all` gives both of them the new column. In the
input, `status` is not required: the column has a default in the
database, which a creation that leaves it out gets (DRF's
`required=False`). Every column that is not nullable and has no default
is required.

```bash
curl -X POST -H 'Content-Type: application/json' \
     -d '{"title": "The Left Hand of Darkness", "year": 1969, "author": 2, "status": "withdrawn"}' \
     localhost:8080/books
```

```json
{"id":4,"title":"The Left Hand of Darkness","year":1969,"status":"withdrawn","author":2}
```

A value that is not a choice is refused, with DRF's message:

```bash
curl -X POST -H 'Content-Type: application/json' \
     -d '{"title": "Dune Messiah", "year": 1969, "author": 1, "status": "lost"}' localhost:8080/books
```

```json
{"status":["\"lost\" is not a valid choice."]}
```

And the books written before have the default:

```bash
curl localhost:8080/books/1
```

```json
{"id":1,"title":"Dune","year":1966,"status":"available","author":1}
```

> **Coming from Django:** `choices=` on a `CharField` checks what a form
> or a serializer writes, but the code still compares strings
> (`status == "withdrawn"`), and a typo there is found by nobody. With
> zeste the column's type is the enum: `Book::status().eq("withdrawn")`
> does not compile, as part 5 shows.

## Filters

The generated `filters.rs` holds an empty *filterset*: a struct whose
fields are query parameters. Let's fill it:

```rust
// crates/catalog/catalog-api/src/books/filters.rs
{{#include ../../tutorial-project/steps/part4/crates/catalog/catalog-api/src/books/filters.rs}}
```

Each field is one parameter. Its name is the name of the parameter, its
type says how the value is read, `path` is the column it filters on, and
`lookup` the comparison: `eq` by default, and `gt`, `lt`, `ge`, `le`,
`ne`, `icontains`… (the [Filters](../filters.md) chapter lists them). It
is django-filter's `NumberFilter(field_name="year", lookup_expr="gt")`.

The doc comments (`///`) are not only for you: they go into the OpenAPI
description of the parameter. The `status` parameter is described there
with its values:

```json
{
  "name": "status",
  "in": "query",
  "required": false,
  "schema": {
    "type": "string",
    "enum": ["available", "withdrawn"],
    "x-enum-descriptions": ["Available", "Withdrawn"],
    "description": "`available`: Available; `withdrawn`: Withdrawn"
  },
  "description": "`?status=withdrawn`"
}
```

```bash
curl 'localhost:8080/books?include=author_details&author=2'
```

```json
{
  "parameters": {…},
  "nav": {"size": 100, "page": 1, "next": null, "prev": null, "count": 3, "pages": 1},
  "results": [
    {"id": 3, "author_details": {"id": 2, "name": "Ursula K. Le Guin"},
     "title": "A Wizard of Earthsea", "year": 1968, "status": "available", "author": 2},
    {"id": 2, "author_details": {"id": 2, "name": "Ursula K. Le Guin"},
     "title": "The Dispossessed", "year": 1974, "status": "available", "author": 2},
    {"id": 4, "author_details": {"id": 2, "name": "Ursula K. Le Guin"},
     "title": "The Left Hand of Darkness", "year": 1969, "status": "withdrawn", "author": 2}
  ]
}
```

(The list is now in the order of the titles: see [Ordering](#ordering)
below.)

```bash
curl 'localhost:8080/books?status=withdrawn&fields=title,status'
```

```json
{
  "parameters": {…}, "nav": {…},
  "results": [{"id": 4, "title": "The Left Hand of Darkness", "status": "withdrawn"}]
}
```

A value of the wrong type is a 400 that names the parameter:

```bash
curl 'localhost:8080/books?author=abc'
```

```json
{"author":["Enter a number."]}
```

```bash
curl 'localhost:8080/books?status=lost'
```

```json
{"status":["Enter a valid value."]}
```

As with django-filter, an empty value and an unknown parameter are
ignored.

## Search

`?search=` looks for words in some fields: DRF's `search_fields`. The
resource says which fields, and how:

```rust
// crates/catalog/catalog-api/src/books/views.rs
#[derive(Resource)]
#[resource(
    model = Book,
    path = "books",
    out = BookOut,
    filters = BookFilters,
    input = BookIn,
    delete
)]
#[rule(anyone)]
#[search(Book::title(), unaccent)]
#[search(Book::author().name(), unaccent)]
#[ordering(by(id, title, year), default("title"))]
pub struct BookResource;
```

`Book::author().name()` follows the foreign key: a book is found by the
name of its author, as `"author__name"` does in Django. `unaccent`
ignores case and accents, so `guin` finds "Le Guin" and `eric` would find
"Éric".

`unaccent` uses a PostgreSQL extension of the same name, which the
database must have. `zeste check` knows which extensions the searches
need, and refuses the application until a domain declares this one:

```text
/books: its search needs the extension `unaccent`, which no domain declares: add `.extension("unaccent")` to the domain of its models
error: the resources need extensions no domain declares, or have options no plugin reads
```

The domain declares it in its models crate:

```rust
// crates/catalog/catalog-models/src/lib.rs
pub fn migrations() -> zeste::migrations::Domain {
    zeste::migrations::domain!("catalog", schema()).extension("unaccent")
}
```

and a migration creates it:

```bash
zeste make --name unaccent
zeste migrate
```

```text
catalog 0003_unaccent
    extension unaccent
```

```sql
-- crates/catalog/catalog-models/migrations/0003_unaccent.sql
-- zeste migration: catalog 0003_unaccent

-- extension unaccent
CREATE EXTENSION IF NOT EXISTS "unaccent";
```

```bash
curl 'localhost:8080/books?search=guin&fields=title'
```

```json
{
  "parameters": {…}, "nav": {…},
  "results": [
    {"id": 3, "title": "A Wizard of Earthsea"},
    {"id": 2, "title": "The Dispossessed"},
    {"id": 4, "title": "The Left Hand of Darkness"}
  ]
}
```

Several words must all match (`?search=le guin`), and a quoted phrase is
one word, as in DRF.

## Ordering

`#[ordering(by(id, title, year), default("title"))]` lists the names a
client may sort by, and the default order. It replaces both DRF's
`ordering_fields` and Django's `Meta.ordering`. A name in `default(..)`
that is not in `by(..)` is a compile error.

```bash
curl 'localhost:8080/books?published_after=1966&ordering=-year&fields=title,year'
```

```json
{
  "parameters": {…}, "nav": {…},
  "results": [
    {"id": 2, "title": "The Dispossessed", "year": 1974},
    {"id": 4, "title": "The Left Hand of Darkness", "year": 1969},
    {"id": 3, "title": "A Wizard of Earthsea", "year": 1968}
  ]
}
```

`-year` sorts in descending order. A name that is not allowed
(`?ordering=price`) is ignored, and the default order applies: the name
comes from the client, and is not an error of yours.

zeste always adds the primary key at the end of an ordering. Two books of
the same year are then always in the same order, so a page never shows a
book twice, and never skips one.

## Pages

Every list is paginated. The default page has 100 objects; the client
chooses with `page` and `page_size`:

```bash
curl 'localhost:8080/books?page_size=3&page=2&fields=title'
```

```json
{
  "parameters": {"page": "page", "pagesize": "page_size"},
  "nav": {"size": 3, "page": 2, "next": null, "prev": 1, "count": 4, "pages": 2},
  "results": [{"id": 4, "title": "The Left Hand of Darkness"}]
}
```

- `nav.count` is the number of objects after the filters and the search;
  `nav.pages` the number of pages.
- `nav.next` and `nav.prev` are page numbers (not URLs, as in DRF), or
  `null`.
- `parameters` tells the client the names of the two parameters.
- `?page=last` is the last page. A page that does not exist
  (`?page=9`) answers the first page, not an error.

> **Coming from Django:** the envelope is not DRF's `{count, next,
> previous, results}`. If you port an API whose clients expect another
> shape, see [Answering as Django did](../django.md).

## Everything together

The parameters combine freely:

```text
GET /books?search=dune&published_after=1960&ordering=-year&page_size=20&fields=title,author_details
```

zeste runs this as one query for the page and one for the count, plus one
for the nested authors: never one query per book.

Next: [Part 5: Users and permissions](part5-users.md).
