# Page sets: pages declared as a resource is

A resource declares an API's list and detail in attributes; a **page
set** declares a site's. The same attributes, the same checks when the
code compiles, the same behaviour: a page set is built of the very
helpers a page written as a function calls
([`page.listing(..)`](lists.md), [`page.object(..)`](lists.md#object),
[`allow`](users.md)), so it can do nothing a function cannot. Choose by
what reads better: a model's list and detail are a page set's; a home
page, a dashboard, a page of several models are functions.

## A first page set

`zeste add pages catalog Book` writes one, its templates with it
([Adding pages](../starting.md#adding-pages)). By hand:

```rust
// crates/zeste/tests/pagesets.rs
{{#include ../../../crates/zeste/tests/pagesets.rs:set}}
```

```rust
Pages::new().set::<BookPages>()
```

| Request | Page | Template |
| --- | --- | --- |
| `GET /livres` | `books:list` | `BookList`, given a [`Listed<Book>`](api:zeste::pages::Listed): the page of rows the request asks for, searched, filtered, ordered |
| `GET /livres/{slug}` | `books:detail` | `BookDetail`, given the book (the 404 page without it) |

The keys of `#[pages(..)]`:

| | |
| --- | --- |
| `model = Book`, `path = "livres"` | the model, the path (required) |
| `name = "books"` | the prefix of its pages' names (`books:list`, `books:detail`); the path by default |
| `lookup = slug` | the column the detail's path names a book by (`/livres/{slug}`); the key by default (`/livres/{id}`) |
| `filters = BookFilters` | the list's filterset, a resource's ([Filters](../filters.md)) |
| `like = BookResource` | the filters, search and ordering of that resource ([below](#like)) |
| `query = my_books` | `fn(&Ctx) -> Query<Book>`: the rows its pages may show (a member's loans); every row by default |
| `list(template = T, page_size = 20)` | the list page |
| `detail(template = T)` | the detail page |
| `cached(600)` | its pages kept ten minutes, the same for everyone ([Kept pages](cache.md)) |
| `input = BookIn` | what its forms read: the model's input |
| `create(..)`, `update(..)`, `delete(..)` | its forms ([below](#forms)) |
| `own_pages` | an `#[own_pages]` block adds pages of its own |
| `lang = Lang` | a site in several languages ([Languages](languages.md)) |
| `path(Fr = "livres", En = "books")` | a path per language ([below](#languages)), in place of `path = "…"` |

`#[rule(..)]` says who may read which page, as a resource's: its
actions are the set's pages (`list`, `detail`), and a page no rule names
is read by no one. One rule at least: a set without one does not
compile. `#[search(..)]` and `#[ordering(..)]` are a resource's.

## The templates

A template is given what its page read, and the page's call, to add
what it shows besides: Django's `get_context_data`, typed.

```rust
// crates/zeste/tests/pagesets.rs
{{#include ../../../crates/zeste/tests/pagesets.rs:templates}}
```

[`ListTemplate<Book>`](api:zeste::pages::ListTemplate) and
[`DetailTemplate<Book>`](api:zeste::pages::DetailTemplate) each have one
`async fn new`: the list's lines made (their URLs written), another
query run, a fragment kept, the site's [`Common`](lists.md#common)
frame asked for (`let frame = page.common::<Frame>().await?;`, one line,
as in a function page: a set gives its templates nothing a function
page does not get). A template that does not implement the trait of its
page does not compile:

```text
error: `BookList` is not a list page's template of `Book`
```

## Forms and pages of its own {#forms}

```rust
// crates/zeste/tests/pageset_forms.rs
{{#include ../../../crates/zeste/tests/pageset_forms.rs:set}}
```

| Request | Page | What it does |
| --- | --- | --- |
| `GET /livres/nouveau` | `books:create` | the empty form |
| `POST /livres/nouveau` | `books:create_sent` | `page.create::<BookIn>()`: the book's page after, the form again with a 422 when refused |
| `GET /livres/{slug}/modifier` | `books:update` | the form filled from the book (the model serializes: `FormState::of`) |
| `POST /livres/{slug}/modifier` | `books:update_sent` | `page.update::<BookIn>(&book)` |
| `GET /livres/{slug}/supprimer` | `books:delete` | the book, and a form to confirm |
| `POST /livres/{slug}/supprimer` | `books:delete_sent` | `page.delete(&book)`, then the list (or the site's root) |
| `POST /livres/{slug}/emprunter` | `books:borrow` | the set's own page |

`input = BookIn` is the model's input, the API's ([Inputs](../inputs.md)),
and forms without one do not compile. A form's path is written
(`create(template = T, path = "nouveau")`), `new`, `edit` and `delete`
by default. The create and update forms share one template, a
[`FormTemplate<Book>`](api:zeste::pages::FormTemplate), given the
[`FormState`](api:zeste::pages::FormState) and the object to change (none
to create):

```rust
// crates/zeste/tests/pageset_forms.rs
{{#include ../../../crates/zeste/tests/pageset_forms.rs:templates}}
```

The rules name the forms as pages: `#[rule(staff, actions(create,
update, delete))]`; a form's `GET` and `POST` are read by the same.

**Pages of its own**, `#[pages(.., own_pages)]` and an
[`#[own_pages]`](api:zeste::pages::own_pages) block: each method marked
`#[page(GET|POST, path = "…")]` is a page of the set, below its path, or
with `detail` below an object's, the object given to the method (the 404
page without it). The set's rules name it (`actions(borrow)`); `zeste
check` says a rule that names a page the set does not have.

## Like a resource: `like = R` {#like}

A site's list often searches, filters and orders as the API's does.
`like = BookResource` takes that resource's filterset, `#[search]` and
`#[ordering]`, written once:

```rust
// crates/zeste/tests/pagesets.rs
{{#include ../../../crates/zeste/tests/pagesets.rs:like}}
```

- The resource is of the set's model: one of another model does not
  compile (`` `like = R` names a resource of `Author`, not of the page
  set's model `Book` ``).
- The set says no `filters = …`, `#[search]` or `#[ordering]` of its own
  besides (the derive refuses it): one list, one place.
- The **rules stay the set's**: a resource's rules have modes (a reader
  who sees some rows only, some fields hidden) a page does not have, and
  a site's readers are often not the API's (the catalogue everyone's,
  the API the staff's).

## A path per language {#languages}

On a site in several languages, `path(..)` names each language's word,
and so does each form's `path(..)`:

```rust
// crates/zeste/tests/pageset_langs.rs
{{#include ../../../crates/zeste/tests/pageset_langs.rs:set}}
```

| | French (the master) | English | Spanish |
| --- | --- | --- | --- |
| `books:list` | `/livres` | `/en/books` | `/es/livres` |
| `books:detail` | `/livres/{slug}` | `/en/books/{slug}` | `/es/livres/{slug}` |
| `books:delete` | `/livres/{slug}/supprimer` | `/en/books/{slug}/remove` | `/es/livres/{slug}/supprimer` |

The languages are the variants of `lang`: one it does not have is a
compile error (`no variant … named De`), `path(..)` without `lang = …`
too. A language not named (Spanish here) is served at the master's
paths under its prefix, and `zeste check` warns of it, as for a [function
page](languages.md#paths). The lookup's segment (`{slug}`) is the same
in every language; the forms' words default to `new`, `edit`, `delete`
in every language. The pages of an `#[own_pages]` block are below the
set's path of each language.

## What is checked

| Mistake | When |
| --- | --- |
| a page set without a rule | `cargo build`: "a page set says who may read its pages" |
| forms without an input | `cargo build`: "a page set's forms read an input" |
| a rule naming a page the set does not have | `cargo build`: "the page set has no page `detail`: its pages are list" |
| a template that does not take what its page gives | `cargo build` |
| an ordering name, a search, a lookup that is not a column | `cargo build` |
| a page the API's routes hide, two pages of one path | `zeste check` ([Routing](routing.md)) |

`zeste routes` lists a set's pages with their readers:

```text
(the pages)
  /livres                                  GET   the page `books:list`, anyone
  /livres/{slug}                           GET   the page `books:detail`, signed in
```

## The same pages as functions

Each page of a set is a function page of a few lines; a page that
outgrows the set is written so, with the same pieces:

| A page set says | A function calls |
| --- | --- |
| `list(..)`, `filters`, `#[search]`, `#[ordering]`, `page_size` | `page.listing(q).filters::<F>().search(..).order(..).size(n).rows()` |
| `detail(..)`, `lookup = slug` | `page.object(q, "slug", Book::slug())` |
| `#[rule(authenticated)]` | `Page::get(..).allow(Who::Authenticated)` |
| `cached(600)` | `.cached(Duration::from_secs(600))` |
| a template's `new(.., page)` | the handler's own code |

## Coming from Django

| Django | zeste |
| --- | --- |
| `ListView`, `DetailView` | a page set's `list(..)`, `detail(..)` |
| `model`, `paginate_by`, `ordering`, `slug_field` | `model`, `page_size`, `#[ordering]`, `lookup` |
| `get_queryset` | `query = f` |
| `CreateView`, `UpdateView`, `DeleteView`, `form_class` | `create(..)`, `update(..)`, `delete(..)`, `input = BookIn` |
| a view mixed in (`@action` on a viewset, a view of its own) | `#[own_pages]`, `#[page(POST, detail)]` |
| `get_context_data` | the template's `async fn new(.., page)` |
| `template_name` | `template = T`, an askama template |
| `LoginRequiredMixin` | `#[rule(authenticated)]` |
| `app_name = "books"`, `{% url "books:detail" %}` | `name = "books"`, `page.url("books:detail", ..)` |
