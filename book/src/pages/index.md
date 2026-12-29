# Pages: HTML rendered by the server

zeste serves APIs, and it serves **pages**: HTML written by the server,
one per URL, read by a browser without JavaScript, by a search engine,
kept by a CDN. A site's public pages, a shop's catalog, a blog, a
back-office's few forms: what Django's views and templates do.

A page is a first-class client of zeste, as a resource is. It has a name
and a path, a handler (an `async fn`) that reads the database through
the same `Ctx` as a resource, and an [askama](https://askama.rs/)
template, checked when the code compiles: a variable the template names
and the handler does not give is a build error, not a blank in
production.

```rust
// crates/zeste/tests/pages_one.rs
fn site() -> Pages {
    Pages::new()
        .page(Page::get("home").every_path("").to(home))
        .page(Page::get("bread").every_path("pain/{slug}").to(bread))
        .page(Page::get("order").every_path("commander").to(order_form))
        .page(Page::post("order_sent").every_path("commander").to(order))
}

zeste::Application::new("Bakery", "1").with(site())
```

## Pages or an API and a front end?

| You want | Use |
| --- | --- |
| public pages indexed by search engines, the same for every reader, kept by a CDN | pages |
| a site in several languages, a URL per language (`/en/…`) | pages, with the feature `i18n` |
| a few forms (a contact, an order), a back-office's simple screens | pages |
| a rich application (an editor, a map, a dashboard updated live) | the API, and a front end (Angular, Svelte, React) that reads it; [`Assets`](assets.md) serves its build |
| both | both: pages answer what no resource serves; islands of JavaScript in a page read the API |

The pages and the API live in one application: one database, one user
(the access cookie of [zeste-auth](../signing-in.md#cookies) signs in
the pages and the API alike), one cache.

## One language, or several

A site in **one language** turns on the feature `pages` (the crate
`zeste-pages`, re-exported as `zeste::pages`) and nothing
else. Its pages have one path each, its handlers take a `PageCall`:

```toml
zeste = { version = "…", features = ["pages"] }
```

A site in **several languages** also turns on `i18n`: each page has a
path per language (`/ingredient-cosmetique/talc`,
`/en/cosmetic-ingredient/talc`), its handler takes a `PageCall<Lang>`,
and the page's language is read by its translated fields:

```toml
zeste = { version = "…", features = ["pages", "i18n"] }
```

The rest is the same. The guide starts with one language;
[Languages](languages.md) adds them.

## Two ways to write a page

The API is written two ways: a [resource](../resources.md) declares a
model's list and objects in attributes, a [view](../views.md) is written
as functions. Pages are the same: a [page set](page-sets.md) declares a
model's list, detail and forms in attributes, a page of its own is a
function. Both have the same power: a page set's pages are function
pages made of the same helpers (`page.listing(..)`, `page.object(..)`,
`page.create::<I>()`, `allow(..)`), and a function page can do all a
page set does. A model's list, detail and forms read best as a page set;
a home page, a dashboard, a page of several models, as functions.

## This section

It follows the section [The API](../resources.md), level by level:

| Page | What | In The API |
| --- | --- | --- |
| [A first site](first-site.md) | a site in one language, end to end: a page, its handler, its template, a layout | |
| [Routing](routing.md) | how a request finds its page: the API and the plugins first, the most specific page, one form of each path (a `301`), pages built apart and included, `zeste routes` | [Resources](../resources.md#which-routes-exist), [Nested routes](../nested-routes.md) |
| [Page sets](page-sets.md) | a model's list, detail and forms declared as a resource is (`#[derive(PageSet)]`), and pages of its own | [Resources](../resources.md), [Actions](../actions.md) |
| [Templates: askama](templates.md) | what a page shows: the template language in full, checked when the code compiles | [Serializers](../serializers.md) |
| [Forms and writes](forms.md) | a form read by the model's input, as the API's: each field's error, the values sent back; the model created, changed, deleted | [Inputs](../inputs.md) |
| [Lists and details](lists.md) | a model's list (filters, search, ordering, pages, the links between them) and one object; what every page shows (`Common`) | [Filters](../filters.md), [Pagination](../pagination.md), [Parameters](../parameters.md) |
| [Users and rights](users.md) | who may read a page (`allow`), the anonymous sent to the sign-in page, how often (`throttle`) | [Authentication](../authentication.md), [Signing in](../signing-in.md), [Permissions](../permissions.md), [Throttling](../throttling.md) |
| [Pages as functions](pages-and-forms.md) | a page's call (`PageCall`), its segments, URLs by name, the query string, a form read by hand, redirections | [Views](../views.md) |
| [Languages](languages.md) | a site in several languages (`i18n`): a path per language, `hreflang`, the UI's words, translated fields in a page | |
| [Kept pages and fragments](cache.md) | a page kept by a CDN and by zeste's cache, who shares it, pieces of a page kept on their own | [Cache](../cache.md) |
| [Error pages](errors.md) | 404, 403, 500 as pages; JSON for a client that asks JSON; what `zeste check` says | |
| [Feeds, sitemaps, redirects, assets](assets.md) | RSS, sitemaps, old addresses moved or gone, the front end's files | [OpenAPI](../openapi.md): what describes the site to others |

## Coming from Django

| Django | zeste |
| --- | --- |
| `ListView`, `DetailView` declared | a [page set](page-sets.md): `#[derive(PageSet)]` |
| `ListView`, `DetailView`, context processors | [`page.listing(..)`](lists.md), `page.object(..)`, `Common` |
| `TemplateView`, `render(request, "x.html", context)` | a [`Page`](api:zeste::pages::Page) and its handler, `Html::of(template)` |
| Django's templates, Jinja2 | askama: Jinja's syntax, checked when the code compiles ([Templates](templates.md)) |
| `path("bread/<slug>/", …, name="bread")` | `Page::get("bread").every_path("pain/{slug}")` ([Routing](routing.md)), or `#[page(GET, "pain/{slug}")]` on the view, its segments typed arguments ([Typed pages](pages-and-forms.md#typed)) |
| `include("blog.urls")`, `app_name`, `APPEND_SLASH` | `Pages::include("blog", blog())`, names `blog:…`; `trailing_slash(..)` |
| `{% url "bread" slug %}`, `reverse()` | `page.url("bread", &[("slug", &slug)])` |
| `request.GET`, `request.POST` | `page.query("page")`, [`page.form()`](api:zeste::pages::PageCall::form) |
| a `ModelForm`, `form.errors`, `CreateView`, `UpdateView` | the model's input: `page.create::<I>()`, `page.update::<I>(&row)`, a `FormState` ([Forms and writes](forms.md)) |
| a `Form` class of no model | the handler's own checks ([Forms](pages-and-forms.md#forms)) |
| `redirect("home")` | `Html::redirect(&page.url("home", &[]))` |
| `request.user` | `page.ctx.user` |
| `login_required`, `LOGIN_URL`, `staff_member_required` | `.allow(Who::Authenticated)`, `Pages::sign_in(..)`, `.allow(Who::Staff)` ([Users and rights](users.md)) |
| `i18n_patterns`, `LocaleMiddleware`, `gettext_lazy` in `urls.py` | a prefix per language, a path per language ([Languages](languages.md)) |
| `{% trans %}`, `.po` files | an enum of the UI's words, a `match` per language |
| `handler404`, `handler500`, `handler403` | `Pages::not_found`, `Pages::error`, `Pages::status_page(403, ..)` |
| `cache_page`, `ConditionalGetMiddleware`, `vary_on_cookie`, `never_cache` | `Page::cached(ttl)`, an `ETag` and 304, `.by(By::User)`, `Page::personal()` |
| `{% cache 600 menu %}…{% endcache %}` | `page.fragment("menu", ttl).html(..)`, `{{ menu }}` |
| `staticfiles`, WhiteNoise | `Assets::folder`, or `Assets::embedded` (in the binary) |
| `django.contrib.syndication`, `sitemaps`, `redirects` | `Feed`, `Sitemap`, `SitemapIndex`, `Redirects` |
| `CsrfViewMiddleware` | the request's origin checked ([Signing in](../signing-in.md#cookies)) |

What is not there: widgets written by zeste (`{{ form.as_p }}`: the
site writes its fields, once, as askama macros), template tags that read
the database (a template is given what it shows), loading a template at
run time (askama's are compiled in).
