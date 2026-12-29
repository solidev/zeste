# Error pages

A site's errors are pages of the site: the 404 in its layout, with its
menu, in the reader's language. A client of the API that asks for JSON
gets the API's JSON instead.

## When an error page answers {#when}

The pages answer **what no other route serves** (the application's
fallback, [`Setup::fallback`](api:zeste::api::Setup::fallback)): the
API's resources and the plugins' routes come first. An error page
answers:

| What happened | Status |
| --- | --- |
| a path no page serves | 404 |
| a page that answers `PageError::NotFound` (the bread does not exist) | 404 |
| a segment that does not parse (`/n/abc` for an `i64`) | 404 |
| a page read with a method it does not answer (`POST` to a `Page::get`, a `PUT`) | 405, `Allow: GET, HEAD` |
| a page that answers `PageError::Status(403)`, `Status(410)`… | its status |
| `?` on the API's refusal (`ApiError::Forbidden`) | its status |
| a failure: `PageError::Internal(why)`, a database's error, a template that fails | 500, `why` logged, not shown |
| the request refused before its page: a bad token, a form from another site (CSRF) | its status (401, 403): the plain page, the site's pages not called |

## Which page answers {#which}

```rust
// crates/zeste/tests/pages.rs
Pages::new()
    // …
    .not_found(not_found)
    .status_page(403, forbidden)
    .error(failed)
    .json_under("/api")
```

1. the page of the status,
   [`status_page(n, ..)`](api:zeste::pages::Pages::status_page)
   (`not_found(..)` is the 404's);
2. else the error page, [`error(..)`](api:zeste::pages::Pages::error),
   for every status: the 500, a 403 or a 410 without its own page;
3. else a plain page in English that says the status ("Not Found",
   "Forbidden", "Gone").

A site that says nothing answers the plain pages: it works, and looks
like nothing.

## A page of the site's own {#custom}

An error page is a handler as a page's, given the `PageCall` of the
request (its language, its user, its URLs) and, but for `not_found`, the
error:

```rust
// crates/zeste/tests/pages.rs
async fn not_found(page: PageCall<Lang>) -> Result<Html, PageError> {
    Html::of(format!("404 ({})", page.lang().code()))
}

async fn failed(page: PageCall<Lang>, error: PageError) -> Result<Html, PageError> {
    Html::of(format!("{} ({}): {error}", error.status(), page.lang().code()))
}
```

A real site renders a template of its layout, with the menu and a link
home:

```html
<!-- templates/errors/404.html -->
{% extends "base.html" %}
{% block title %}Page introuvable · {{ super() }}{% endblock %}
{% block content %}
<h1>Cette page n'existe pas</h1>
<p><a href="{{ home }}">Retour à l'accueil</a></p>
{% endblock %}
```

```rust
#[derive(Template)]
#[template(path = "errors/404.html")]
struct NotFoundPage {
    menu: Fragment,
    home: String,
}

async fn not_found(page: PageCall) -> Result<Html, PageError> {
    Html::of(NotFoundPage {
        menu: menu(&page).await?,
        home: page.url("home", &[]),
    })
}
```

- The **status** is the error's: the handler's `Html` says 200, the
  answer says 404. `error.status()` tells the error page which it is.
- **`page.name()`** is the page that failed, `""` for a path no page
  serves; `page.segment(..)` reads its segments (a 410 that names what
  is gone).
- **The language** is the page's, else the path's prefix's: `/en/nothing`
  is answered in English ([Languages](languages.md#errors)).
- An error page that fails itself is the plain page of its status: an
  error page cannot loop.
- An error page is **never kept** by a cache; a fragment it shows (the
  menu) is kept as anywhere.
- A 404 the [redirects](assets.md#redirects) table knows is its
  redirection, before any 404 page.
- **A 500 page shows nothing of the failure**: `why` is in the log.
  `error` is given for the status; `{error}` in the test above shows it
  for the test's sake.

## JSON for who asks JSON {#json}

A client of the API that asks for a path no resource serves gets the
API's error, not a page:

- when the request's `Accept` ranks a JSON type (`application/json`,
  `…+json`) above HTML;
- or when its path is under a prefix given to
  [`json_under`](api:zeste::pages::Pages::json_under) (`/api`), whatever
  it accepts.

Every error is then the API's JSON for its status, zeste's sentence in
the page's language (here French at the root, English under `/en`):

```text
GET /en/nothing   Accept: application/json   → 404 {"detail": "Not found."}
GET /n/3          Accept: application/json   → 403 {"detail": "Vous n'avez pas la permission d'effectuer cette action."}
GET /api/nothing                             → 404 {"detail": "Pas trouvé."}
```

A browser (`Accept: text/html,…`), `*/*` or no `Accept` gets the page.
The answer says `Vary: Accept`, so a cache keeps the two apart.

**In the site's words.** The `detail` is DRF's English sentence, as the
API's. A site in another language words it, per status and language:

```rust
// crates/zeste/tests/pages.rs
site().json_detail(|status, lang| match (status, lang) {
    (404, Lang::Fr) => Some("Page introuvable.".to_owned()),
    (404, Lang::Es) => Some("Página no encontrada.".to_owned()),
    _ => None,                                   // zeste's sentence, in the page's language
})
```

```text
GET /nothing      Accept: application/json   → 404 {"detail": "Page introuvable."}
GET /en/nothing   Accept: application/json   → 404 {"detail": "Not found."}
GET /es/nothing   Accept: application/json   → 404 {"detail": "Página no encontrada."}
```

Without `json_detail`, the body is DRF's, zeste's sentence in the page's
language: `{"detail": "Pas trouvé."}` on a French page, `"Not found."`
on an English one.

The language is the page's, else the path's prefix's (a site in one
language is given `OneLanguage`). Every JSON error of the site takes it,
those refused before a page (a bad token, a form from another site)
included; the API's resources keep their own.

## What `zeste check` says {#check}

| Problem | |
| --- | --- |
| the page `a` has no path | a site in one language: `.every_path("…")` |
| the page `a` has no path in `fr` | a site in several: the master says one at least |
| (a warning) the page `a` has no path in `es`: served at the master's | each language says one, `.path(Lang::Es, "…")`, or `.every_path(..)` |
| the page `a` has other segments in `en` (y) than in `fr` (x) | a URL is written with the same segments in every language |
| the pages `a` and `b` have one path, `/a/{}` | the first is answered |
| 2 pages are named `b` | a URL is written by a page's name |
| the page `b` has no handler | `.to(handler)` |
| the site's page for 302: an error page is for a status from 400 to 599 | `status_page` is for an error |
| the page `c` is kept by mode: a page has no rule | `by(By::User)`, `By::Groups`, `By::Everyone` or `By::custom(..)` |

A segment read under a name its path does not have, and a URL written
for a page or a segment that does not exist, are found at run time (a
500 page; a `#` URL and a warning in the log).
