# Part 3: The catalogue as a page set

A **resource** declares an API's list, detail and writes in attributes.
A **page set** does the same for pages: Django's `ListView`,
`DetailView`, `CreateView`, `UpdateView` and `DeleteView`, in one
declaration, checked when the code compiles.

## `zeste add pages`

The functions of part 2 are taken out (their pages would have the same
paths), and the tool writes the page set:

```text
{{#include ../../site-project/out/p3-add-pages.txt}}
```

It wrote:

- `src/books/mod.rs`: `BookForm`, the model's input (what a form
  writes, as the API's [inputs](../inputs.md)); `BookPages`, the page
  set; a struct per template, each named by `#[zeste::template("list.html")]`
  and with the trait of its page;
- beside it, in `src/books/`: `list.html`, `detail.html`, `form.html`,
  `delete.html`, each extending `base.html`; and `templates/fields.html`,
  the form's fields as askama macros, shared by every form
  ([Where templates live](../pages/templates.md#where));
- `.set::<books::BookPages>()` in `pages()`;
- `serde::Serialize` on `Book`: a change's form is filled from the book.

```text
{{#include ../../site-project/out/p3-routes-generated.txt}}
```

## The set, made ours

The books are named by their slug, not their key: `lookup = slug`. The
rest is what the tool wrote:

```rust
// crates/catalog/catalog-pages/src/books/mod.rs
{{#include ../../site-project/steps/part3/crates/catalog/catalog-pages/src/books/mod.rs:set}}
```

- `#[rule(..)]` are a resource's ([Permissions](../permissions.md)):
  everyone reads the list and the books, the staff writes them. A page
  no rule names is read by no one; a set without a rule does not
  compile.
- `list(..)`, `detail(..)`, `create(..)`, `update(..)`, `delete(..)`
  are its pages, each with its template.

The list's template is given what its page read, and the page's call:

```rust
{{#include ../../site-project/steps/part3/crates/catalog/catalog-pages/src/books/mod.rs:list}}
```

A template that does not take what its page gives does not compile:

```text
error: `BookList` is not a list page's template of `Book`
```

The detail's template adds what the page shows besides the book: who
wrote it, another query. It is Django's `get_context_data`, typed:

```rust
{{#include ../../site-project/steps/part3/crates/catalog/catalog-pages/src/books/mod.rs:detail}}
```

## An author, and their books

An author's page lists their books: what [nested
routes](../nested-routes.md) are to the API. A set of one page:

```rust
// crates/catalog/catalog-pages/src/authors/mod.rs
{{#include ../../site-project/steps/part3/crates/catalog/catalog-pages/src/authors/mod.rs:set}}
```

```rust
// crates/catalog/catalog-pages/src/lib.rs
{{#include ../../site-project/steps/part3/crates/catalog/catalog-pages/src/lib.rs:13:}}
```

```text
{{#include ../../site-project/out/p3-routes.txt}}
```

The pages are named by their set: `books:list`, `books:detail`
(Django's `app_name`). The same pages as part 2, less code:

```text
{{#include ../../site-project/out/p3-book.txt}}
```

```text
{{#include ../../site-project/out/p3-author.txt}}
```

The forms are the staff's, and no one is signed in yet:

```text
{{#include ../../site-project/out/p3-new.txt}}
```

**Which to choose?** A model's list, detail and forms read best as a
page set. A home page, a dashboard, a page of several models are
functions. A page set's pages are functions made of the same pieces as
part 2's (`page.listing`, `page.object`): neither way can do what the
other cannot ([Two ways to write a page](../pages/index.md#two-ways-to-write-a-page)).

Next: [what a reader can ask of the list](part4-lists.md).
