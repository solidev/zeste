# The files of an application: zeste's style

[Organising an application](crates.md) cuts an application into crates,
and `cargo build` and `zeste doctor` hold you to those rules. Inside a crate,
nothing is checked: you can put your files where you like. This page
describes how zeste lays them out: the `zeste` tool writes this layout,
`zeste inspect` writes it, and the sample, the tutorials and the book
follow it. Following it is **recommended, not required**. zeste works the
same either way. The reasons are below, so you can weigh them for your
own project.

## In short

```text
crates/catalog/
  catalog-models/src/
    lib.rs            the index: mod, pub use, schema(), migrations()
    author.rs         one model, and what belongs to it alone
    book.rs           (its enum of choices, its scopes, its hooks)
  catalog-api/src/
    lib.rs            the index: pub mod, api()
    books/            one resource, one folder
      mod.rs            what the folder gives
      serializers.rs    what goes out, what comes in
      filters.rs        its filters
      views.rs          the resource and its actions
  catalog-pages/
    src/books/        one page set, one folder
      mod.rs            the page set
      list.html         its templates, beside it
      detail.html
    src/home.rs       a page function and its one template,
    src/home.html       beside it
    templates/        what every page shares: base.html, fields.html
```

| What | Where | Named |
| --- | --- | --- |
| a model | `<domain>-models/src/<model>.rs` | the model in snake case: `Book` in `book.rs`, `RailCar` in `rail_car.rs` |
| what belongs to one model (an enum of choices, its scopes, a hook) | the model's file, below it | |
| what several models share | a file named after what it is (`choices.rs`, `defaults.rs`) | |
| a resource | `<domain>-api/src/<models>/`: `mod.rs`, `serializers.rs`, `filters.rs`, `views.rs` | the model in snake case, plural: `books/` |
| a small resource (a nested route, a view) | `<domain>-api/src/<name>.rs`, until it grows | |
| a page set | `<domain>-pages/src/<models>/`: `mod.rs` and its templates beside it (`#[zeste::template("list.html")]`) | as a resource: `books/` |
| a page function with one template | `<domain>-pages/src/<name>.rs` and `<name>.html` beside it, until it grows | |
| what pages share (a layout, the forms' macros, error pages) | `<domain>-pages/templates/` | `base.html`, `fields.html` |
| a crate's `lib.rs` | modules, re-exports, the crate's one function (`schema()`, `api()`, `pages()`) | |

## A model in its file

`zeste add model catalog Book …` writes `catalog-models/src/book.rs`, and
gives `lib.rs` three lines:

```rust
// crates/catalog/catalog-models/src/lib.rs
{{#include ../tutorial-project/steps/part2/crates/catalog/catalog-models/src/lib.rs}}
```

`mod book;` keeps the module private, and `pub use book::*;` gives what
it holds to the crate's users: other crates write `catalog_models::Book`,
never `catalog_models::book::Book`. A file is a place to write the
model, not a name the rest of the application has to know.

Inside the crate, a model names its neighbours through the crate root:

```rust
// crates/catalog/catalog-models/src/book.rs
{{#include ../tutorial-project/steps/part2/crates/catalog/catalog-models/src/book.rs:1:4}}
```

The imports are one group, in the order `cargo fmt` gives them.

## A resource in its folder

`zeste add resource catalog Book` writes the folder `books/`. Its
`mod.rs` says what the folder gives, and `lib.rs` mounts it with one line
in the chain of `api()`. The serializers, the filters and the views each
have their own file: they change for different reasons, and are read on
their own.

A resource that is only a few lines (a nested route, a view, a resource
with no filters) can be one file, `wagons.rs`. Make it a folder once it
grows, as the sample's `fleet-api/src/wagons.rs` and `trains/` show.
A folder holds only the files it needs: the sample's `network-api/src/lines/`
searches and orders in its resource and has no `filters.rs`.

A resource whose actions are about several topics gives each its file
in the folder, a named set of actions (`cancel.rs`, `downloads.rs`,
`uploads.rs` in the sample's `booking-api/src/reservations/`), which its
resource lists: `views.rs` keeps the resource, its modes and its hooks
([Actions in several files](actions.md#action-sets)).

## Why

**You find a thing by its name.** The model `Book` is in `book.rs`, its
resource in `books/`, its serializer in `books/serializers.rs`. You need
no search, and neither does a newcomer, a code review or an editor's
file picker.

**Small files are read whole.** A model with its attributes, its choices
and its scopes fits on a screen. A file of five hundred lines is
scrolled, and the part you need is somewhere in it. The same holds for
an AI assistant: it reads the file it needs, not the domain's whole
models crate.

**A change touches the files it is about.** Adding a field to `Book`
changes `book.rs`, and nothing else in the crate. Two people working on
two models edit two files, and their branches merge without conflicts.
A review shows a diff that names the model in its path.

**The tool and you write the same thing.** `zeste add` and `zeste inspect`
write a model in its own file, a resource in its own folder. When your
own code follows the same layout, generated and handwritten code look
alike, and the tool can keep adding to a crate it did not fully write
(it edits `lib.rs` only in the places it recognises).

**Django's layout, one step further.** A Django app has one
`models.py`, `serializers.py` and `views.py`, and each grows with the
app: large Django projects end up splitting them into packages
(`models/__init__.py`, `models/book.py`). zeste starts from that split.

What it does **not** change: the compile time. Rust compiles a crate as
a whole, so one file or ten make no difference to `cargo build`. That is
what the crates are for ([Why an application is several
crates](crates.md#why-an-application-is-several-crates)).

## When not to

The layout is a default. A crate of three tiny models can keep them in
`lib.rs`, and a crate of a hundred models can group them in folders by
subject (`src/geo/`, with its own `mod.rs`). What matters is that a model
is easy to find and its file easy to read. zeste's tools find a model in
any file of its crate, so `zeste add resource` and `zeste add pages` work
with any layout.
