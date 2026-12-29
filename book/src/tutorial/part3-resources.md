# Part 3: A first resource

A **resource** is a model served over HTTP: what Django REST framework
calls a `ModelViewSet`. It gives a list, a detail, and the writes.

## Generating it

```bash
zeste add resource catalog Book --rule anyone
zeste add resource catalog Author --rule anyone
```

```text
  wrote crates/catalog/catalog-api/src/books/mod.rs
  wrote crates/catalog/catalog-api/src/books/serializers.rs
  wrote crates/catalog/catalog-api/src/books/filters.rs
  wrote crates/catalog/catalog-api/src/books/views.rs
  edited crates/catalog/catalog-api/src/lib.rs
  edited crates/catalog/catalog-api/src/lib.rs
```

`--rule anyone` opens the resource to everyone, signed in or not. By
default the tool writes a resource for the staff only: an endpoint that a
generator opens by default is an endpoint that gets deployed open by
mistake. We open both resources now to try them, and we will close them
properly in [part 5](part5-users.md).

Each resource is a folder with the files a DRF developer expects:

| File | Holds | In DRF |
| --- | --- | --- |
| `serializers.rs` | what a book looks like in an answer, and what can be written | `serializers.py` |
| `filters.rs` | the query parameters that filter the list | a `django-filter` `FilterSet` |
| `views.rs` | the resource: its model, its path, its rules | `views.py` |

The tool also added the resource to the domain's `api()`, in
`crates/catalog/catalog-api/src/lib.rs`:

```rust
// crates/catalog/catalog-api/src/lib.rs
{{#include ../../tutorial-project/out/generated/p3/crates/catalog/catalog-api/src/lib.rs:11:}}
```

That is the whole of the routing: there is no `urls.py` and no router to
register.

## The resource

```rust
// crates/catalog/catalog-api/src/books/views.rs
use catalog_models::Book;
use zeste::Resource;

use super::filters::BookFilters;
use super::serializers::{BookIn, BookOut};

/// Everyone reads and writes the books.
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
pub struct BookResource;
```

The struct is empty: everything is in the attributes. `model` is the
model, `path` the URL, `out` the serializer of the answers, `input` what
can be written, `filters` the filterset, and `delete` allows deletions.
`#[rule(anyone)]` says who may use it. (The tool also wrote a block of
comments that reminds you of the syntax; delete it once you have read
it.)

`zeste routes` lists what it serves:

```text
catalog
  /books                                   GET POST
  /books/{id}                              GET PUT PATCH DELETE
  /authors                                 GET POST
  /authors/{id}                            GET PUT PATCH DELETE
```

## Two structs: what goes out, what comes in

The generated `serializers.rs` has two structs. DRF uses one
`ModelSerializer` for both directions, with `read_only` and `write_only`
flags; zeste uses two, because what a client reads and what it may write
are rarely the same.

```rust
// crates/catalog/catalog-api/src/books/serializers.rs, as the tool wrote it
use catalog_models::Book;

/// A book as the API shows it: every column.
#[zeste::serializer(model = Book, fields = all, mandatory(id))]
pub struct BookOut {
    // … a reminder of the syntax …
}

/// What can be written on a book.
#[zeste::input(model = Book, fields = all)]
pub struct BookIn {
    // … a reminder of the syntax …
}
```

`fields = all` is DRF's `fields = "__all__"`: each struct gets a field
per column of the model, written by the attribute when the code
compiles. `mandatory(id)` says that the key is always sent.

**Every field of the output is an `Option`.** A client can ask for some
fields only (you will see how below). A field it did not ask for is not
read from the database, and stays `None`.

**Every field of the input is an `Option` too**, for another reason: a
`PATCH` sends only some fields. The input knows from the model which
fields are required on a creation.

What the model says, each field takes:

- The fields have the model's types: the keys are a `BookId` and an
  `AuthorId`, as in the model. In the JSON they are plain numbers.
- The key `author_id` is sent under the name of the relation
  (`"author": 1`), as DRF does, and read under the same name; the input
  checks that the author exists, with a clear error on the field.
- The title's `max_length` is checked before the database sees it.
- The input writes every column but the key, which the database gives.

`cargo expand` shows the structs the attributes wrote, which you could
also write by hand with `#[derive(Serializer)]` and `#[derive(Input)]`
([Serializers](../serializers.md#fields-from-the-model)).

Let's add to them. A book should be able to send its whole author when
the client asks for it:

```rust
// crates/catalog/catalog-api/src/books/serializers.rs
{{#include ../../tutorial-project/steps/part3/crates/catalog/catalog-api/src/books/serializers.rs}}
```

- `#[nested(key = author_id, on_request)]` is a nested serializer, like a
  nested `AuthorSerializer` in DRF. `on_request` means it is sent only
  when the client asks for it. A field that is not a column is written
  beside the generated ones; one written with a column's name replaces
  it.

And for the authors, an output with a count of their books:

```rust
// crates/catalog/catalog-api/src/authors/serializers.rs
{{#include ../../tutorial-project/steps/part3/crates/catalog/catalog-api/src/authors/serializers.rs}}
```

`#[annotated(expr = …)]` is DRF's field backed by a queryset
`.annotate(...)`. `Author::books()` is the reverse relation declared in
part 2, and `.count()` counts it, in the same SQL query as the list.

## What the compiler checks here

The names and the types in these attributes are checked when the code
compiles. A count is a `bigint` in SQL; read it as an `i32`, and the
build stops at the expression:

```text
error[E0277]: an annotated field cannot read a `i64` as a `i32`
   --> crates/catalog/catalog-api/src/authors/serializers.rs:9:24
    |
  9 |     #[annotated(expr = Author::books().count(), on_request)]
    |                        ^^^^^^^^^^^^^^^^^^^^^^^ this expression gives a `i64`
```

A name that the nested serializer does not have is refused the same way,
at the name (here `fields(id, nmae)`, to send only some of the author's
fields):

```text
error[E0080]: evaluation panicked: `fields(..)` of `author_details` names `nmae`: AuthorOut has no such field
  --> crates/catalog/catalog-api/src/books/serializers.rs:11:54
   |
11 |     #[nested(key = author_id, on_request, fields(id, nmae))]
   |                                                      ^^^^ evaluation of `books::serializers::_` failed here
```

In Django, both mistakes would wait for the first request that reads
these fields.

Run `zeste serve`, and let's use the API.

## Creating

```bash
curl -X POST -H 'Content-Type: application/json' \
     -d '{"name": "Frank Herbert"}' localhost:8080/authors
curl -X POST -H 'Content-Type: application/json' \
     -d '{"name": "Ursula K. Le Guin"}' localhost:8080/authors
```

```json
{"id":1,"name":"Frank Herbert"}
{"id":2,"name":"Ursula K. Le Guin"}
```

```bash
curl -X POST -H 'Content-Type: application/json' \
     -d '{"title": "Dune", "year": 1965, "author": 1}' localhost:8080/books
```

```json
{"id":1,"title":"Dune","year":1965,"author":1}
```

Add two more books the same way: *The Dispossessed* (1974) and *A Wizard
of Earthsea* (1968), both by author 2.

A creation answers `201 Created`, with the object as a read would show
it.

## Validation errors

An author that does not exist:

```bash
curl -X POST -H 'Content-Type: application/json' \
     -d '{"title": "Children of Dune", "year": 1976, "author": 9}' localhost:8080/books
```

```json
{"author":["Invalid pk \"9\" - object does not exist."]}
```

Several problems at once:

```bash
curl -X POST -H 'Content-Type: application/json' \
     -d '{"title": "", "year": "soon"}' localhost:8080/books
```

```json
{"author":["This field is required."],"title":["This field may not be blank."],"year":["Invalid value."]}
```

The answer is a `400 Bad Request`, with a list of messages per field: the
same shape, and mostly the same messages, as DRF. A client written for a
DRF API reads them as it always has.

## Reading

```bash
curl localhost:8080/books
```

```json
{
  "parameters": {"page": "page", "pagesize": "page_size"},
  "nav": {"size": 100, "page": 1, "next": null, "prev": null, "count": 3, "pages": 1},
  "results": [
    {"id": 1, "title": "Dune", "year": 1965, "author": 1},
    {"id": 2, "title": "The Dispossessed", "year": 1974, "author": 2},
    {"id": 3, "title": "A Wizard of Earthsea", "year": 1968, "author": 2}
  ]
}
```

(The answers in this tutorial are shown indented; the server sends them
on one line.)

A list is always paginated. `nav` says where you are: the page size, the
page number, the next and previous pages, the number of objects and of
pages. `results` holds the objects. We will come back to it in part 4,
with the order of the list: by key for now.

One object:

```bash
curl localhost:8080/books/1
```

```json
{"id":1,"title":"Dune","year":1965,"author":1}
```

```bash
curl localhost:8080/books/99
```

```json
{"detail":"Not found."}
```

## Choosing the fields

The client chooses the fields with three query parameters: `fields`
(only these), `omit` (all but these) and `include` (the default ones,
plus these):

```bash
curl 'localhost:8080/books?fields=title,author_details'
```

```json
{
  "parameters": {…}, "nav": {…},
  "results": [
    {"id": 1, "author_details": {"id": 1, "name": "Frank Herbert"}, "title": "Dune"},
    {"id": 2, "author_details": {"id": 2, "name": "Ursula K. Le Guin"}, "title": "The Dispossessed"},
    {"id": 3, "author_details": {"id": 2, "name": "Ursula K. Le Guin"}, "title": "A Wizard of Earthsea"}
  ]
}
```

`id` is there because it is `mandatory`. The fields come in DRF's
order: the key, the fields written in the struct, then the model's
columns, the keys to other models last. The authors are read for the
whole page in **one** query, whatever the number of books: there is no
N+1 problem to think of, and no `select_related` to remember.

```bash
curl 'localhost:8080/authors?include=books_count'
```

```json
{
  "parameters": {…}, "nav": {…},
  "results": [
    {"id": 1, "books_count": 1, "name": "Frank Herbert"},
    {"id": 2, "books_count": 2, "name": "Ursula K. Le Guin"}
  ]
}
```

A name that is not a field is an error, not silently ignored:

```bash
curl 'localhost:8080/books?fields=price'
```

```json
{"detail":"Unknown field(s): price."}
```

This one is a `400`: the name comes from the client, so only the request
can find it.

## Changing and deleting

```bash
curl -X PATCH -H 'Content-Type: application/json' \
     -d '{"year": 1966}' localhost:8080/books/1
```

```json
{"id":1,"title":"Dune","year":1966,"author":1}
```

`PATCH` changes the fields it sends; `PUT` expects them all. `DELETE
/books/{id}` answers `204 No Content`. Deleting an author who still has
books is refused, because the foreign key says `on_delete = restrict`:

```bash
curl -X DELETE localhost:8080/authors/1
```

```json
{"detail":"This object cannot be deleted: catalog_book still refers to it.","referenced_by":"catalog_book"}
```

The answer is a `409 Conflict`, and names the table that still refers
to the author.

> **Coming from Django:** where are `get_queryset`, `perform_create` and
> `get_serializer_class`? They exist, under other names: the rows a user
> may see are a *permission mode* (part 5), and code that runs during a
> write is a *hook* (part 5 too). The [Resources](../resources.md)
> chapter has the full map.

Next: [Part 4: Lists](part4-lists.md).
