# Part 1: A first page

Django starts with `startproject`, a view and a URL. zeste starts with
`zeste new`, two models, and a crate for the pages.

## The project and its models

```bash
zeste new library --domain catalog
cd library
zeste add model catalog Author name:String slug:String
zeste add model catalog Book title:String slug:String year:i32
```

The models are the first tutorial's ([Part 2](../tutorial/part2-models.md)),
with a `slug` each: the name in a URL (`/books/the-dispossessed`), and
two columns of the book's own, `available` and `added`:

```rust
// crates/catalog/catalog-models/src/author.rs
{{#include ../../site-project/steps/part1/crates/catalog/catalog-models/src/author.rs:6:}}
```

```rust
// crates/catalog/catalog-models/src/book.rs
{{#include ../../site-project/steps/part1/crates/catalog/catalog-models/src/book.rs:7:}}
```

```text
{{#include ../../site-project/out/p1-make.txt}}
```

The library starts with five books (`seed.sql`, in the project).

## A crate for the pages

A domain's pages are a layer of their own, above its API:

```text
{{#include ../../site-project/out/p1-add-layer.txt}}
```

`catalog-pages` has zeste with its feature `pages`, and
[askama](https://askama.rs), the template language: Jinja's syntax,
compiled with the code. Its `pages()` gives the domain's pages; the
application merges every domain's into one site:

```rust
// app/src/lib.rs
{{#include ../../site-project/out/generated/p1/app/src/lib.rs:9:}}
```

## The home page

A page is a name, a path, and a function: Django's `path("", views.home,
name="home")` and its view.

```rust
// crates/catalog/catalog-pages/src/lib.rs
{{#include ../../site-project/steps/part1-home/crates/catalog/catalog-pages/src/lib.rs:7:}}
```

```rust
// crates/catalog/catalog-pages/src/home.rs
{{#include ../../site-project/steps/part1-home/crates/catalog/catalog-pages/src/home.rs}}
```

The handler reads the database through `page.ctx`, as a resource does,
and gives the template what it shows. The template is a struct: a field
the template names and the struct does not have is a compile error, not
a blank page in production.

```html
<!-- crates/catalog/catalog-pages/templates/base.html -->
{{#include ../../site-project/steps/part1-home/crates/catalog/catalog-pages/templates/base.html}}
```

```html
<!-- crates/catalog/catalog-pages/src/home.html -->
{{#include ../../site-project/steps/part1-home/crates/catalog/catalog-pages/src/home.html}}
```

`home.html` is beside `home.rs`, which names it
(`#[zeste::template("home.html")]`); it extends the layout, which every
page shares and which stays in the crate's `templates/`, and fills its
block, as in Django ([Where templates live](../pages/templates.md#where)).
[Templates](../pages/templates.md) tells the language in full.

```text
{{#include ../../site-project/out/p1-routes.txt}}
```

`zeste serve`, then:

```text
{{#include ../../site-project/out/p1-home.txt}}
```

A path no page serves is the site's 404 page (one of its own comes with
[Error pages](../pages/errors.md)):

```text
{{#include ../../site-project/out/p1-nothing.txt}}
```

The API's routes and zeste's own (`/auth`, `/docs`) are served first; the
pages answer every other path ([Routing](../pages/routing.md)).

Next: [the catalogue, written as functions](part2-functions.md).
