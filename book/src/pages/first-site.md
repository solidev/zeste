# A first site

A bakery's site, in French only: a home page that lists the breads, a
page per bread, an order form. The code is zeste's test of a site in one
language, `crates/zeste/tests/pages_one.rs`, and its templates beside
it, `crates/zeste/tests/bakery/`.

## The crates

```toml
# Cargo.toml of the application
[dependencies]
zeste = { version = "…", features = ["pages"] }
askama = "0.16"
```

zeste does not impose askama's version: the application adds it, and its
templates are derived by it. zeste needs only `Display` from a template.

A page's template is a file **beside the Rust that renders it**, named
by `#[zeste::template("list.html")]`; what every page shares (a layout,
macros) may also live in the crate's `templates/` folder
([Where templates live](templates.md#where)).

## A layout

Every page of the site shares its frame: the `<head>`, the menu, the
footer. The frame is a template of its own, with **blocks** the pages
fill:

```html
<!-- tests/bakery/base.html -->
<!DOCTYPE html>
<html lang="fr">
<head>
  <title>{% block title %}La boulangerie{% endblock %}</title>
</head>
<body>
  <nav>{{ menu }}</nav>
  <main>
  {%- block content %}{% endblock -%}
  </main>
  {% include "footer.html" %}
</body>
</html>
```

## A page's template

The home page extends the layout and fills its blocks. `{{ super() }}`
writes the layout's own text of the block:

```html
<!-- tests/bakery/list.html -->
{% extends "base.html" %}
{% import "macros.html" as m %}

{% block title %}Nos pains · {{ super() }}{% endblock %}

{% block content %}
<h1>Nos pains</h1>
<ul>
{%- for bread in breads %}
  <li class="{{ loop.cycle(["odd", "even"]) }}">
    {{ loop.index }}. <a href="{{ bread.url }}">{{ bread.name }}</a>
    {{ m::price(bread.cents) }}
    {%- if bread.organic %} <em>bio</em>{% endif %}
  </li>
{%- else %}
  <li>Plus de pain aujourd'hui.</li>
{%- endfor %}
</ul>
{% endblock %}
```

The template is tied to a Rust struct: its fields are what the template
reads, **and the whole family's**: the layout's `menu`, the footer's
`breads`.

```rust
// crates/zeste/tests/pages_one.rs
#[zeste::template("bakery/list.html")]      // tests/bakery/list.html
struct ListPage {
    menu: Fragment,
    breads: Vec<Line>,
}

/// A line of the list, its URL written by the page.
struct Line {
    name: &'static str,
    url: String,
    cents: u32,
    organic: bool,
}
```

A field the template names and the struct does not have, a method that
does not exist, a template file missing, a block closed twice: `cargo
build` says so, with the template's line. [Templates](templates.md)
tells the language in full.

## The handler

A page is answered by an `async fn` given a
[`PageCall`](api:zeste::pages::PageCall) and answering
[`Html`](api:zeste::pages::Html), or a
[`PageError`](api:zeste::pages::PageError) (the 404 page, the 500 page):

```rust
// crates/zeste/tests/pages_one.rs
async fn home(page: PageCall) -> Result<Html, PageError> {
    let menu = menu(&page).await?;
    Html::of(ListPage {
        menu,
        breads: lines(&page),
    })
}

fn lines(page: &PageCall) -> Vec<Line> {
    BREADS
        .iter()
        .map(|b| Line {
            name: b.name,
            url: page.url("bread", &[("slug", &b.slug)]),
            cents: b.cents,
            organic: b.organic,
        })
        .collect()
}
```

`Html::of(template)` renders it (any `Display`: a template, a
`format!`). `page.url("bread", ..)` writes the URL of the page named
`bread`: a page is linked by its name, never by a path written twice.

The test's breads are a constant, to stay short. A real site reads them
through `page.ctx`, the request's context, as a resource does:

```rust
let query = Query::<Bread>::new().order_by([Bread::name().asc()]);
let breads = page.ctx.db.all(&query).await?;     // a database error is the 500 page
```

A page with a segment reads it, typed. A value that does not parse, or
a bread that does not exist, is the 404 page:

```rust
// crates/zeste/tests/pages_one.rs
async fn bread(page: PageCall) -> Result<Html, PageError> {
    let slug: String = page.segment("slug")?;
    let bread = BREADS
        .iter()
        .find(|b| b.slug == slug)
        .ok_or(PageError::NotFound)?;
    Html::of(format!("<h1>{}</h1>", bread.name))
}
```

## The site

The pages together are a plugin, given to the application:

```rust
// crates/zeste/tests/pages_one.rs
fn site() -> Pages {
    Pages::new()
        .page(Page::get("home").every_path("").to(home))
        .page(Page::get("bread").every_path("pain/{slug}").to(bread))
        .page(Page::get("order").every_path("commander").to(order_form))
        .page(Page::post("order_sent").every_path("commander").to(order))
}

let app = Application::new("Bakery", "1").with(site());
```

```text
GET /                → the list
GET /pain/seigle     → <h1>Seigle & noix</h1>
GET /pain/brioche    → 404
POST /commander      → the order, or the form again with its errors
```

`every_path` is a page's path (on a site in several languages, the same
in every language). The pages answer **what no other route serves**:
the API's resources and the plugins' routes (`/auth`, `/docs`) come
first, and a path none serves is the site's 404 page
([Routing](routing.md) says it all, and `zeste routes` lists the pages).

`Pages` is `Pages<OneLanguage>`, `PageCall` is `PageCall<OneLanguage>`
([`OneLanguage`](api:zeste::pages::OneLanguage), their default): a site
in one language never names a language type. [Languages](languages.md)
says what changes with several.

## Next

- [Routing](routing.md): how a request finds its page.
- [Page sets](page-sets.md): the breads' list and pages declared, as
  a resource is.
- [Pages as functions](pages-and-forms.md): the order form, the
  signed-in user, redirections.
- [Kept pages and fragments](cache.md): the menu above is a fragment,
  kept on its own.
- [Error pages](errors.md): the 404 page in the site's layout.
