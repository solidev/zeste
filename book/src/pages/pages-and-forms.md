# Pages as functions: calls, URLs, forms

A page of its own is a function: given the request, it answers HTML.
This page says what the function is given and can do; the API's
counterpart is a [view](../views.md). A model's list, detail and forms
may be declared instead, as a [page set](page-sets.md): its pages are
such functions, made of the same pieces.

## A page {#a-page}

[`Page::get(name)`](api:zeste::pages::Page::get) is a page read with
`GET`; [`Page::post(name)`](api:zeste::pages::Page::post) one a form is
posted to. Its **name** is what its URLs are written by, and what `zeste
check` says of it. Its path follows:

| | |
| --- | --- |
| `.every_path("")` | the site's root |
| `.every_path("pain/{slug}")` | a fixed part, then a **segment** named `slug` |
| `.every_path("n/{year}/{month}")` | several segments |
| `.path(Lang::En, "bread/{slug}")` | a site in several languages: its path in one ([Languages](languages.md)) |
| `.to(handler)` | what answers it |

A path is matched part by part: `pain/{slug}` answers `/pain/seigle`,
not `/pain` nor `/pain/seigle/noix`; of two pages that match, the most
specific (`pain/nouveau` before `pain/{slug}`), and `/pain/seigle/` is a
`301` to `/pain/seigle` ([Routing](routing.md)). A segment is decoded
(`/pain/seigle%20noix` is `seigle noix`). Two pages may share a path
with another method: the order form is `GET /commander`, the order
`POST /commander`. A `HEAD` is the `GET` page without its body. A path
read with a method no page answers is a `405`.

## The handler and `PageCall` {#page-call}

```rust
async fn handler(page: PageCall) -> Result<Html, PageError>
```

[`PageCall`](api:zeste::pages::PageCall) is the request to the page:

| | |
| --- | --- |
| `page.ctx` | the request's context, as a resource's: its database (`page.ctx.db`), its user (`page.ctx.user`), its services (`page.ctx.service::<Cache>()`) |
| `page.request` | the request: its method, path, headers (`page.request.header("user-agent")`), body |
| `page.segment::<T>("slug")` | a segment, read as a `T` (`String`, `i64`, a `Uuid`, any `FromStr`): a value that does not parse is the 404 page |
| `page.query("page")` | a parameter of the query string (`?page=2`), as sent |
| `page.form()` | the form posted ([Forms](#forms)) |
| `page.url("bread", &[("slug", &slug)])` | the URL of a page, by its name |
| `page.absolute(path)` | the same with the site's origin (`https://…`): a mail's links, a feed's |
| `page.name()` | the page's name (`""` for the 404 page of a path no page serves) |
| `page.lang()`, `page.url_in(..)`, `page.alternates()` | a site in several languages ([Languages](languages.md)) |
| `page.fragment(name, ttl)` | a piece kept on its own ([Fragments](cache.md#fragments)) |

A segment read under a name its path does not have is the page's code
and its path disagreeing: a failure (the 500 page) that says so in the
log. A typed page (below) is checked when the code compiles instead.

## Typed pages: segments as arguments {#typed}

[`#[page(..)]`](api:zeste::pages::page) on the handler writes the page
itself: its method, its path, its name (the function's), and each
segment given as an argument of its type, as Django's `<int:batch>`
gives a view's keyword argument:

```rust
// crates/zeste/tests/page_fn.rs
{{#include ../../../crates/zeste/tests/page_fn.rs:pages}}
```

- The function becomes `fn bread() -> Page<Lang>`: `Pages::new().page(bread())`.
  Rules, keeping and throttling are the builder's: `bread().allow(Who::Staff).cached(..)`.
- Each `{segment}` of a path is an argument after `page`, and each such
  argument a segment, **checked by `cargo build`**: a typo (`slg`) or a
  segment no argument takes does not compile, with zeste's sentence.
- An argument is read as its type (`u32`, a `Uuid`, any `FromStr`): a
  value that does not parse is the 404 page.
- `"pain/{slug}"` is the path in every language; `path(Fr = "…", En =
  "…")` one per language, each a variant of the site's languages (one it
  does not have does not compile; one not named is served at the
  master's path, warned of by `zeste check`).
- `name = "order_sent"` names it apart from its function (a form's two
  pages share a path, not a name).

`Page::get(..).to(handler)` stays for a page built at run time (from a
table of the site's pages) or one whose handler is shared.

## URLs by name {#urls}

A page links to another by its name and segments:
`page.url("bread", &[("slug", &"seigle")])` is `/pain/seigle`. A
segment is any `Display` (a key, a number), percent-encoded. A link to
a page that does not exist, or that misses a segment, is `#` and a
warning in the log: write the URLs in the handler, and give them to the
template as texts.

```rust
Line {
    name: b.name,
    url: page.url("bread", &[("slug", &b.slug)]),
    ..
}
```

### From a mail, an action, a job {#links}

Outside a page there is no `page`. An action that mails a link to the
site asks the service `SiteUrls` for it. The crate that writes the mail is
often below the one that has the pages: it declares the page it links to,
by its name and its segments:

```rust
// crates/zeste/tests/page_links.rs
{{#include ../../../crates/zeste/tests/page_links.rs:link}}

{{#include ../../../crates/zeste/tests/page_links.rs:action}}
```

[`url_in`](api:zeste::pages::SiteUrls::url_in) gives the whole address,
`https://example.org/en/password/7/…`, in the language asked for (`url`,
on a site in one language). It takes as many values as the link has
segments, or does not compile. The site says its origin, and the links
written outside it:

```rust
{{#include ../../../crates/zeste/tests/page_links.rs:site}}
```

A mail cannot be taken back, so a wrong link is never `#` there: `zeste
check` compares each link declared with the pages, and one that goes
nowhere is an error when it is written (a 500, logged):

```text
a link to the page `password` gives the segments `id`: the page has `id`, `token`
```

Without `Pages::origin`, a site that declares a link does not pass `zeste
check`: the host a request names is no address to put in a mail.

## What a page answers: `Html` {#html}

| | |
| --- | --- |
| [`Html::of(template)`](api:zeste::pages::Html::of) | the template rendered (any `Display`); `text/html; charset=utf-8`, status 200 |
| `.status(422)` | another status: a form's errors, a `201` |
| `.header("cache-control", "…")` | a header |
| `Html::redirect(url)` | `302 Found` to `url` |
| `Html::redirect_permanent(url)` | `301 Moved Permanently` |
| `Html::xml(text)` | `application/xml` ([Feeds and sitemaps](assets.md#xml)) |

A [`PageError`](api:zeste::pages::PageError) is the site's error page
for its status ([Error pages](errors.md)):

| | |
| --- | --- |
| `PageError::NotFound` | 404: what the page shows does not exist |
| `PageError::Status(403)` | any status: 403, 410… |
| `PageError::Internal(why)` | 500, `why` logged, not shown |
| `?` on an `ApiError` | a 404 stays a 404, a refusal (403, 400…) its status, anything else 500 |
| `?` on a database's error | 500, logged |

**A file** is not a page's answer: a page answers `Html`. A document the
site hands out is an [endpoint](../views.md), which answers a
[`Download`](../actions.md#a-file): `Download::stored(key)` for a file of
the storage, with its `Range` and `ETag`. The page links to it, or
redirects to it (`Html::redirect`) once it has decided who may have it.
The endpoint has its own rule: it is asked directly too.

## Forms {#forms}

A form is posted to a `Page::post`. Its fields are read by name with
[`page.form()`](api:zeste::pages::PageCall::form), a
[`Form`](api:zeste::pages::Form) (Django's `request.POST`):

| | |
| --- | --- |
| `form.get("name")` | the first value, as sent; `None` when missing |
| `form.text("name")` | the value trimmed, `""` when missing: what an empty `<input>` sends |
| `form.parsed::<u32>("count")` | `None` when missing or empty, `Some(Ok(n))`, or `Some(Err(..))` when it does not parse |
| `form.all("tags")` | every value of a name: checkboxes, a `<select multiple>` |
| `form.checked("newsletter")` | a checkbox sent |
| `form.fields()` | every field, in its order |

The form is the body `application/x-www-form-urlencoded` a browser
sends for `<form method="post">`. A file's form
(`multipart/form-data`) is read by the API's resources
([Files](../files.md)).

A form that writes a model is read by the model's input, as the API
reads a body: [Forms and writes](forms.md). A form of no model (an
order, a contact) is checked by the handler, which gives the template
what was sent and an error per field. On an error, the page
is the form again, with a `422`; on success, a redirection (a reload
does not post twice):

```rust
// crates/zeste/tests/pages_one.rs
async fn order(page: PageCall) -> Result<Html, PageError> {
    let form = page.form();
    let mut errors = OrderErrors::default();
    if form.text("name").is_empty() {
        errors.name = Some("Votre nom, s'il vous plaît.");
    }
    match form.parsed::<u32>("count") {
        Some(Ok(1..=50)) => {}
        Some(_) => errors.count = Some("Entre 1 et 50 pains."),
        None => errors.count = Some("Combien de pains ?"),
    }
    if errors.name.is_none() && errors.count.is_none() {
        return Ok(Html::redirect(&page.url("home", &[])));
    }
    let (name, count) = (form.text("name").to_owned(), form.text("count").to_owned());
    Ok(order_page(&page, name, count, errors).await?.status(422))
}
```

```html
<!-- tests/bakery/order.html -->
{% extends "base.html" %}

{% block content %}
<form method="post" action="{{ action }}">
  <input name="name" value="{{ name }}">
  {% if let Some(error) = errors.name %}<p class="error">{{ error }}</p>{% endif %}
  <input name="count" value="{{ count }}">
  {% if let Some(error) = errors.count %}<p class="error">{{ error }}</p>{% endif %}
  <button>Commander</button>
</form>
{% endblock %}
```

What was sent is written back escaped (`value="{{ name }}"`): a quote in
a name cannot close the attribute.

A form that writes a model does not check its fields twice: the
model's input does it, as for the API ([Forms and writes](forms.md)).

**CSRF.** A page's form is posted by the browser with the user's
cookie: zeste-auth checks that the request comes from the site (its
`Origin`), as Django's `CsrfViewMiddleware` does, and a page's own forms
pass ([Signing in: cookies](../signing-in.md#cookies)). No token to put
in the form.

## The signed-in user {#user}

`page.ctx.user` is the request's [`Identity`](api:zeste::api::Identity),
or `None`: the application's `Authenticate`, the same as the API's. With
zeste-auth's [cookies](../signing-in.md#cookies), a browser signed in on
the API is signed in on the pages.

```rust
async fn account(page: PageCall) -> Result<Html, PageError> {
    let Some(user) = &page.ctx.user else {
        return Ok(Html::redirect(&page.url("sign_in", &[])));
    };
    // … user.id, user.groups, user.is_staff
}
```

A page only some may read says so: `.allow(Who::Authenticated)`,
the anonymous sent to the sign-in page ([Users and rights](users.md)).
A page that shows its reader must not be kept for others:
`Page::personal()`, or a cache shared per user ([Kept pages](cache.md)).
