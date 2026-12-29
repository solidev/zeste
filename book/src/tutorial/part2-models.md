# Part 2: Models and migrations

A **model** describes a table, as in Django. In zeste, a model is a Rust
struct with [`#[derive(Model)]`](api:derive@zeste::Model): one field per column.

## Adding two models

The `zeste` tool writes the struct for you:

```bash
zeste add model catalog Author name:String
zeste add model catalog Book title:String year:i32
```

The first one prints what it changed (the second prints the same for
`Book`):

```text
{{#include ../../tutorial-project/out/p2-add-author.txt:2:}}
```

`add model` takes the domain, the name of the model, and its fields as
`name:RustType`. Each model gets a file of its own in the domain's models
crate, named after it (`author.rs`, `book.rs`), and the crate's `lib.rs`
gets its module and a line in the list of the domain's tables. It does
**not** write a migration yet: you will first finish the model by hand.

Open `crates/catalog/catalog-models/src/book.rs`. Each struct comes with
a block of comments that reminds you of the syntax; delete it once you
have read it. (`--bare` leaves it out.)

## Finishing the models

Here are the files as we want them. The author:

```rust
// crates/catalog/catalog-models/src/author.rs
{{#include ../../tutorial-project/steps/part2/crates/catalog/catalog-models/src/author.rs}}
```

The book:

```rust
// crates/catalog/catalog-models/src/book.rs
{{#include ../../tutorial-project/steps/part2/crates/catalog/catalog-models/src/book.rs}}
```

And `lib.rs`, where the tool added a module per model, its items
re-exported (`catalog_models::Book`, not `catalog_models::book::Book`),
and the list of the domain's tables:

```rust
// crates/catalog/catalog-models/src/lib.rs
{{#include ../../tutorial-project/steps/part2/crates/catalog/catalog-models/src/lib.rs}}
```

**A model names its neighbours by `crate::`.** The book's key points to
an author: `book.rs` imports `Author` and `AuthorId` from the crate,
`use crate::{Author, AuthorId};`, and `author.rs` imports `Book`, which
its `#[reverse]` names. The tool imports the types the fields name when
it writes the file; what you add afterwards, you import.

Let's read it piece by piece.

**The table name is explicit.** `#[model(table = "catalog_book")]`
names the table. The tool chose `<domain>_<model>`, the same convention
as Django's `<app>_<model>`.

**The key is `id`.** The field `id` is the primary key, and the
database gives its value (a `bigint` identity column). This is Django's
`BigAutoField`.

**A key is its table's.** The key is `pub id: AuthorId`, `pub id:
BookId`, as the tool wrote it. You do not declare these types: the
derive makes them, one per model, next to it. A `BookId` holds an
`i64`, and is stored, sent and read as one, but it holds a book's key
and nothing else: given where an author's key is expected, it does not
compile. In Django, `book.author_id = book.id` runs, and points the book
at the wrong author. An `i64` field still works; it is a key of any
table ([Primary keys](../models/primary-keys.md#typed-keys)).

**The SQL type comes from the Rust type.** `String` is `text`, or
`character varying(n)` with `max_length = n`; `i32` is `integer`; `i64`
is `bigint`. A column is `NOT NULL` unless its type is an `Option`:
`Option<String>` is Django's `null=True`. The [Models](../models/index.md)
chapter lists every type.

**A foreign key is a field and an attribute.** The column is the field
`author_id`, an `AuthorId`: it holds an author's key. The attribute `#[fk(Author, on_delete = restrict)]` says
which model it points to, and what happens to a book when its author is
deleted: `restrict` refuses the deletion, like Django's
`on_delete=PROTECT`. (`cascade` and `set_null` exist too.)

The relation gets its name from the field: `author_id` gives a relation
called `author`. You will use it in queries as `Book::author()`.

**The way back is declared too.** In Django, a `ForeignKey` silently
gives the other model a `book_set` (or the `related_name`). In zeste,
nothing is guessed: `#[reverse(name = books, model = Book, fk =
"author_id")]` on `Author` says "an author has `books`: the rows of
`Book` whose `author_id` is this author". You will use it in part 3 to
count each author's books.

> **Coming from Django:** each model has typed *paths* to its columns
> and relations: `Book::title()`, `Book::author()`,
> `Book::author().name()`. They replace the strings of Django's
> querysets (`"author__name"`). A typo is a compile error, not a
> `FieldError` at run time.

## Writing the migration

```bash
zeste make
```

```text
catalog 0001_initial
    create catalog_author
    create catalog_book
    key catalog_book.author_id
```

This is `manage.py makemigrations`. zeste compares the models with the
state recorded by the previous migrations, and writes what changed. The
migration is **plain SQL**, in
`crates/catalog/catalog-models/migrations/0001_initial.sql`:

```sql
-- zeste migration: catalog 0001_initial

-- create catalog_author
CREATE TABLE "catalog_author" (
    "id" bigint GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY,
    "name" character varying(100) NOT NULL
);

-- create catalog_book
CREATE TABLE "catalog_book" (
    "id" bigint GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY,
    "title" character varying(200) NOT NULL,
    "year" integer NOT NULL,
    "author_id" bigint NOT NULL
);

-- key catalog_book.author_id
ALTER TABLE "catalog_book" ADD CONSTRAINT "catalog_book_author_id_fkey" FOREIGN KEY ("author_id") REFERENCES "catalog_author" ("id") ON DELETE RESTRICT;
CREATE INDEX "catalog_book_author_id_idx" ON "catalog_book" ("author_id");
```

You can read it, review it in a pull request, and change it by hand if
you need to. Beside it, `0001_initial.state.json` records what the
models looked like, so that the next `zeste make` knows what changed; and
`embedded.rs` lists the files so that they are compiled into the
application. You commit all three.

Notice that the foreign key got an index without asking, as in Django.

## Applying it

```bash
zeste migrate
```

```text
applied catalog 0001_initial
```

`zeste status` shows what the database has applied (`showmigrations`):

```text
[x] catalog 0001_initial
```

## Changing a model

Change a model, run `zeste make` again, and you get a second migration
with only the difference. If you rename a field, `zeste make` cannot tell
a rename from a deletion plus an addition, so it asks you (or you say it
with `--rename book.old_name=new_name`).

A model changed without its migration is a mistake that the compiler
cannot see. `zeste check` finds it, and so does `cargo test`, through the
test that `zeste new` wrote in `app/tests/schema.rs`: the forgotten
migration does not reach production. You will see it happen in
[part 4](part4-lists.md#a-field-of-choices), when the books get a status.

## What we have

Two tables, created by a migration you can read. `zeste diagram --types`
draws them, from what zeste knows of the models ([Drawing the
models](../cli.md#drawing-the-models)): their columns, their keys, and
the relation of a book to its author, named `author` and, back from the
author, `books`:

```d2 title="The catalogue after part 2: an author has books (zeste diagram --types)"
{{#include ../../tutorial-project/out/p2-models.d2}}
```

There is still no endpoint: that is the next part.

Next: [Part 3: A first resource](part3-resources.md).
