# Routing: how a request finds its page

Django reads a request's path against `urls.py`, from top to bottom.
zeste has no `urls.py`: the API's routes come from its
[resources](../resources.md) and [views](../views.md), the plugins add
theirs, and the pages answer the rest. This page says in which order,
how a path matches a page, and how pages built apart are put together.

## The order {#order}

A request is answered by the first of these that serves its path:

| | What | Its paths |
| --- | --- | --- |
| 1 | the API: resources, views, actions | under their domain's prefix (`/api/trains/{id}`) |
| 2 | the plugins' routes | `/auth/…`, `/docs`, `/status`, `/metrics`, an [`Assets`](assets.md#assets) folder (`/static/…`) |
| 3 | the pages | every other path |
| 4 | the site's 404 page | a path no page serves ([Error pages](errors.md)) |

The pages are the application's **fallback**: they see only what the
API and the plugins did not take. A page whose path a route of the
API or of a plugin takes is never reached; `zeste check` says so:

```text
the page `logo` (`/static/logo`) is not reached where `/static/{*rest}` matches:
a plugin's route is served first; give the page another path
```

`zeste routes` lists them all, the pages last:

```text
$ cargo run -- routes
…
(the pages)
  /pain/{slug}                             GET   the page `bread`
  /pain/nouveau                            GET   the page `new_bread`
  /blog/{slug}                             GET   the page `blog:post`
```

## How a path matches a page {#matching}

A page's path is cut at its `/` and matched part by part:

- a **fixed part** (`pain`) matches itself;
- a **segment** (`{slug}`) matches any one part, decoded
  (`seigle%20noix` is `seigle noix`); the handler reads it typed,
  [`page.segment::<T>("slug")`](api:zeste::pages::PageCall::segment), and
  a value that does not parse is the 404 page;
- a path matches only a URL of as many parts: `pain/{slug}` answers
  `/pain/seigle`, not `/pain` nor `/pain/seigle/noix`.

**The most specific page wins, whatever the order** the pages were
added in. Of two pages that match a path, the one whose first differing
part is fixed is chosen: `pain/nouveau` answers `/pain/nouveau`, and
`pain/{slug}` every other bread, even when it was added first.

```rust
// crates/zeste/tests/pages_routing.rs
{{#include ../../../crates/zeste/tests/pages_routing.rs:site}}
```

Two pages of the same shape (`pain/{slug}` and `pain/{name}`, with the
same method) are a mistake `zeste check` refuses. Two pages that hide
each other only **partly** are a warning: `pain/{slug}` and
`{shop}/contact` both match `/pain/contact`, where neither is the more
specific on every part; the first fixed part wins (the bread's page),
and `zeste check` names the URL, in case the contact page was meant
there too:

```text
warning: the pages `bread` (`/pain/{slug}`) and `contact` (`/{shop}/contact`) both match
`/pain/contact`: `bread` is answered there, never `contact`; give one a fixed part the
other has not, if that is not meant
```
 A page with the path
but not the method is a `405`, its `Allow` header saying the methods
the path has: the order form is `GET /commander`, the order `POST
/commander`. A `HEAD` is answered by the `GET` page: the same status and
headers (its `Content-Length` the page's), no body, as Django's. Another
method (`PUT`, `DELETE`) is a `405` on a page's path, a `404` elsewhere.

## One form of each path: the trailing slash {#trailing-slash}

A site answers each page at **one** URL: a search engine counts
`/pain/seigle` and `/pain/seigle/` as two pages. Its paths end without a
`/`, by default; a `GET` of another form, with a trailing slash or
doubled slashes, is a **`301`** to the site's, its query kept:

```text
GET /pain/seigle/       → 301, Location: /pain/seigle
GET //pain//seigle?x=1  → 301, Location: /pain/seigle?x=1
GET /rien/              → 404 (no page there: nothing to move to)
```

A site that wants its paths to end with a `/`, as Django's `APPEND_SLASH`
does, says so; the URLs it writes (`page.url(..)`) follow:

```rust
Pages::new().trailing_slash(TrailingSlash::Always)   // /pain/seigle/
```

A `POST` is never moved (a browser would not post its form again): it is
answered at the form it was sent to, or 404. The API has its own setting
([Trailing slashes](../resources.md#trailing-slashes)), which answers the
other form with a 404: a client of an API writes its URLs once.

## Names and URLs {#names}

A page is linked to by its **name**, never by a path written twice:
`page.url("bread", &[("slug", &slug)])` is `/pain/seigle`, Django's
`reverse("bread", args=[slug])` and `{% url "bread" slug %}`. The URL
is written in the site's trailing slash and, on a site in several
languages, in the page's language ([Languages](languages.md)).

## Pages built apart: `include` {#include}

A site of many pages is cut as its application is: each crate builds
its own `Pages`, and the application **includes** them under a prefix,
as Django's `include("blog.urls")` with an `app_name`:

```rust
// crates/blog/src/pages.rs
pub fn blog() -> Pages {
    Pages::new().page(Page::get("post").every_path("{slug}").to(post))
}

// the application
Pages::new()
    .page(Page::get("home").every_path("").to(home))
    .include("blog", blog::blog())          // /blog/{slug}, named `blog:post`
```

[`include(prefix, pages)`](api:zeste::pages::Pages::include) puts the
pages under `prefix` in their paths and in their names
(`page.url("blog:post", ..)`, Django's `{% url "blog:post" %}`).
[`include_as(name, path, pages)`](api:zeste::pages::Pages::include_as)
gives each its own (`include_as("blog", "journal", ..)`:
`/journal/{slug}`, named `blog:post`; `""` for the root). Only the pages
are taken: the error pages, the languages' prefixes, the origin, the
sign-in page and the other settings are the site's, and `zeste check`
says so of included or merged pages that bring their own.

## Coming from Django

| Django | zeste |
| --- | --- |
| `urls.py`, `urlpatterns` | the API's resources and views, the plugins' routes, then `Pages` |
| `path("pain/<slug:slug>/", views.bread, name="bread")` | `Page::get("bread").every_path("pain/{slug}").to(bread)` |
| `<int:pk>`, path converters | a segment read typed: `page.segment::<i64>("pk")?` |
| the first pattern that matches | the most specific page, whatever the order |
| `include("blog.urls")`, `app_name = "blog"` | `.include("blog", blog())`, names `blog:…` |
| `reverse()`, `{% url %}` | `page.url(name, segments)` |
| `APPEND_SLASH` | `trailing_slash(TrailingSlash::Always)`; the other form a `301` either way |
| `show_urls` (django-extensions) | `zeste routes` |
