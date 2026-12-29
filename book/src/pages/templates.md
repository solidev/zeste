# Templates: askama

zeste renders a page with any `Display`, and the templates it is written
for are [askama](https://askama.rs/)'s: Jinja's syntax (Django's
templates' cousin), **compiled with the code**. A template is a file
tied to a Rust struct; `cargo build` reads it, checks every variable,
method and filter it names against the struct's types, and writes Rust
that renders it. No template is read at run time, none fails at run time
for a name: the contract of zeste ([What zeste checks](../contract.md))
reaches the HTML.

This page is a guide to askama 0.16 for a zeste site, taken from
[askama's book](https://askama.rs/en/stable/), which stays the
reference, and checked by zeste's tests (`crates/zeste/tests/askama_guide.rs`,
`crates/zeste/tests/pages_one.rs`).

## A template and its struct {#struct}

```rust
#[zeste::template("list.html")]             // list.html, beside this Rust file
struct ListPage {
    menu: Fragment,
    breads: Vec<Line>,
}

Html::of(ListPage { menu, breads })        // in a page's handler
```

The struct is the template's **context**: a template reads its fields,
calls its methods, and nothing else (no global, no request, no
database). What a page shows is loaded by its handler, then given.

`#[zeste::template("list.html")]` writes askama's
`#[derive(askama::Template)]` with the file's path ([Where templates
live](#where)); askama's options follow the file:

| `#[zeste::template("list.html", ..)]` | |
| --- | --- |
| `"list.html"` | the file, from the Rust file's folder; its extension says how it is escaped |
| `escape = "none"` | no escaping, whatever the extension (a text mail) |
| `block = "content"` | renders only that block of the template (a piece for htmx) |
| `whitespace = "suppress"` | the template's [whitespace](#whitespace) rule |
| `print = "code"` | prints the Rust askama writes, while building: to understand an error |

A template written inline needs no file: askama's own derive,
`#[derive(Template)] #[template(source = "<p>{{ name }}</p>", ext =
"html")]`.

## Where templates live {#where}

A page's template is **beside the Rust that renders it**: they are read
together. What every page shares is in the crate's `templates/`:

```text
catalog-pages/src/books/
  mod.rs          the page set (or the page functions)
  list.html       #[zeste::template("list.html")]
  detail.html
  parts/row.html  #[zeste::template("parts/row.html")], or included
catalog-pages/src/home.rs, home.html     a page function and its template
catalog-pages/templates/
  base.html       the layout, the forms' macros, the error pages
```

- `#[zeste::template("list.html")]` names a file **relative to the folder
  of the Rust file** that holds the struct (`"parts/row.html"`,
  `"../shared.html"`). A file that is not there does not build: "`lst.html`
  is not beside src/books/mod.rs (src/books/lst.html): a template named
  here is a file in the same folder".
- The macro writes askama's derive itself: the struct does not derive
  `Template` too. It is on a struct or an enum (an enum's per-variant
  templates use askama's derive, as below). The crate depends on askama
  as before; `use askama::Template` brings `render()` when it is called.
- `{% extends "base.html" %}`, `{% include "row.html" %}` and `{% import
  "fields.html" %}` look **beside the template first**, then in the
  template folders: `templates/` beside `Cargo.toml`, or those of an
  `askama.toml`:

```toml
[general]
dirs = ["templates"]          # relative to the crate's root; several allowed
whitespace = "preserve"       # the default: suppress, minimize
```

- `zeste messages` reads the templates beside the Rust (the files under
  `src/` with a template's extension) as it reads `templates/`.

**Without the macro**: an `askama.toml` with `dirs = ["src", "templates"]`
lets askama's own derive find them, `#[derive(Template)]
#[template(path = "books/list.html")]`, at the price of paths written
from `src/` rather than from the Rust file.

A template's struct may borrow (`struct Page<'a> { name: &'a str }`),
be generic, or be an enum (a variant per template: askama's
`#[derive(Template)]`, `#[template(..)]` on each). A struct's methods are the template's helpers:

```rust
impl ListPage {
    fn organic(&self) -> usize {
        self.breads.iter().filter(|b| b.organic).count()
    }
}
```

```html
<p>{{ organic() }} pains bio</p>
```

## Expressions {#expressions}

`{{ expression }}` writes a value, escaped. What the expression may be:

| | |
| --- | --- |
| `{{ name }}`, `{{ bread.name }}`, `{{ breads[0].name }}` | a field, a field's field, an index |
| `{{ organic() }}`, `{{ name.len() }}`, `{{ bread.price().round() }}` | a method of the struct (bare), a method of a value |
| `{{ self::euros(cents) }}`, `{{ crate::MAX }}` | a function, a constant, by its path |
| `{{ "texte" }}`, `{{ 42 }}`, `{{ true }}` | literals |
| `{{ count + 1 }}`, `{{ total / count }}`, `{{ a == b }}`, `{{ !done }}` | Rust's operators and precedence: `+ - * / %`, `== != < > <= >=`, `&& \|\| !` |
| `{{ flags bitand 1 }}`, `bitor`, `xor` | bit operators, renamed (`\|` is a filter's) |
| `{{ first ~ " " ~ last }}` | texts joined |
| `{{ cents as f64 / 100.0 }}` | `as` between primitive types |
| `{{ format!("{:>4}", n) }}` | a Rust macro |
| `{{ maybe? }}` | a `Result`'s value; its error stops the rendering (the 500 page) |
| `{{ x is defined }}` | is there a variable `x` (in a layout shared by pages that give it or not) |

An `Option` is not written by itself (it is not `Display`): read it
with [`if let`](#conditions), or a [filter](#filters) (`defined_or`,
`assigned_or`).

**A comment**: `{# not in the page #}`, across lines, nested.

## Escaping {#escaping}

A template whose extension is `html`, `htm`, `xml` (and `j2`, `jinja`,
`jinja2`) **escapes what it writes**: `<`, `>`, `&`, `"`, `'` become
`&#60;`, `&#62;`, `&#38;`, `&#34;`, `&#39;`. A bread named `Seigle &
noix` is written `Seigle &#38; noix`; a name with `<script>` is text.
The template's own text is not escaped, only what `{{ }}` writes.

| | |
| --- | --- |
| `{{ html\|safe }}` | written as it is: HTML the application trusts (a text rendered from Markdown by the server) |
| `{{ value\|e }}`, `escape` | escaped in a template that does not escape (a `.txt`) |
| `{{ value\|escape("html") }}` | with a named escaper |
| numbers | never escaped (nothing to escape) |

A value of a type that implements `askama::filters::HtmlSafe` is written
as it is: zeste's [`Fragment`](api:zeste::pages::Fragment) does (it was
escaped by its own template), so does a template rendered inside
another. Never put `|safe` on what a user wrote.

## Filters {#filters}

`{{ value|filter }}`, `{{ value|filter(arg) }}`, chained left to right:
`{{ name|trim|upper }}`. A filter's optional arguments may be named:
`{{ n|pluralize(plural = "x") }}`.

| Filter | What |
| --- | --- |
| `upper`, `lower`, `capitalize`, `title` | case: `TEXTE`, `texte`, `Texte`, `Un Texte` |
| `trim` | spaces around removed |
| `truncate(20)` | at most 20 characters, then `...` |
| `wordcount` | the number of words |
| `center(30)` | centered on 30 characters |
| `indent(4)` | lines after the first indented (`indent(4, true, true)`: the first and the blank ones too) |
| `linebreaks`, `linebreaksbr`, `paragraphbreaks` | a text's lines as `<p>` and `<br/>`, escaped first |
| `fmt("{:.2}")` | the value through a format (`{{ price\|fmt("{:.2}") }}`) |
| `format(a, b)` | a format string's arguments (`{{ "{} / {}"\|format(a, b) }}`) |
| `join(", ")` | an iterable's items joined |
| `pluralize`, `pluralize("pain", "pains")` | `""` or `"s"`, or the singular or plural given, by a number (`1` singular, else plural) |
| `filesizeformat` | `1024` is `1.02 kB` |
| `urlencode`, `urlencode_strict` | percent-encoded for a URL (`strict` encodes `/` too) |
| `default("—")`, `defined_or("—")`, `assigned_or("—")` | a value missing (`defined_or`: a variable not defined; `assigned_or`: empty, `0`, `None`, an `Err`) replaced |
| `json`, `json(2)` | the value as JSON (askama's feature `serde_json`; `<script>` and a `'…'` attribute only) |
| `unique`, `reject(x)` | an iterable without its repeats, without `x` |
| `safe`, `escape` / `e` | see [Escaping](#escaping) |
| `ref`, `deref` | `&value`, `*value` |

**A filter of the application** is a function in a module named
`filters`, where the template is derived, marked `#[askama::filter_fn]`.
Its first argument is the value, its second askama's runtime values
(unused, mostly), then its own arguments:

```rust
// crates/zeste/tests/pages_one.rs
mod filters {
    /// `{{ cents|euros }}`: `350` is `3,50 €`.
    #[askama::filter_fn]
    pub fn euros(cents: &u32, _: &dyn askama::Values) -> askama::Result<String> {
        Ok(format!("{},{:02} €", cents / 100, cents % 100))
    }
}
```

```html
<span class="price">{{ bread.cents|euros }}</span>
```

What it answers is escaped as any value. A filter whose result is HTML
answers `askama::filters::Safe(html)`. askama's own filters win over
one of the same name.

A whole block through a filter: `{% filter upper %}…{% endfilter %}`.

## Variables {#let}

```html
{% let total = breads.len() %}
{% let label = "Nos pains" %}
{% let mut count = 0 %}
{% for b in breads %}{% mut count += 1 %}{% endfor %}
```

A variable lives in its block (an `if`, a `for`). `{% set %}` is the
same as `{% let %}`. A text made of template is a `String`:
`{% let title %}Nos {{ kind }}{% endlet %}`.

## Conditions {#conditions}

```html
{% if breads.is_empty() %}
  <p>Plus de pain.</p>
{% else if breads.len() == 1 %}
  <p>Le dernier pain.</p>
{% else %}
  <p>{{ breads.len() }} pains.</p>
{% endif %}
```

`elif` is `else if`. A condition is a Rust expression: a text's
emptiness is `{% if !name.is_empty() %}`.

**`if let`** reads an `Option` or a `Result`:

```html
{% if let Some(error) = errors.name %}<p class="error">{{ error }}</p>{% endif %}
```

**`match`** reads an enum, each variant once (askama checks the match
is exhaustive, as Rust does):

```html
{% match order.status %}
  {% when Status::Ready %}<p>Prête.</p>
  {% when Status::Late with (minutes) %}<p>{{ minutes }} min de retard.</p>
  {% when Status::Cancelled { reason } %}<p>Annulée : {{ reason }}</p>
  {% else %}<p>En cours.</p>
{% endmatch %}
```

`when Some with (x)` or `when Some(x)`, `when 1 | 2`, `when _`;
`{% else %}` is the last `when _`.

## Loops {#loops}

```html
<ul>
{% for bread in breads %}
  <li class="{{ loop.cycle(["odd", "even"]) }}">{{ loop.index }}. {{ bread.name }}</li>
{% else %}
  <li>Plus de pain aujourd'hui.</li>
{% endfor %}
</ul>
```

| | |
| --- | --- |
| `loop.index`, `loop.index0` | the turn, from 1, from 0 |
| `loop.first`, `loop.last` | the first turn, the last |
| `loop.cycle(["odd", "even"])` | the array's items in turn |
| `{% else %}` | written when the loop has no turn |
| `{% for b in breads if b.organic %}` | the items a condition keeps (`loop` counts them) |
| `{% break %}`, `{% continue %}` | as in Rust |
| `{% for (name, url) in links %}` | a tuple's parts |
| `{% for i in 1..=10 %}` | a range |

What is looped over is anything Rust iterates by reference
(`Vec`, slice, `HashMap`, an iterator a method answers). **An item is a
reference**: a field reads through it (`b.organic`), a comparison
dereferences it (`{% if *n == 3 %}`; in a loop's own condition, `{% for
n in ns if **n % 2 == 1 %}`).

## Layouts: `extends` and `block` {#extends}

A layout names blocks; a page's template extends it and fills them:

```html
<!-- base.html -->
<title>{% block title %}La boulangerie{% endblock %}</title>
<main>{% block content %}{% endblock %}</main>
```

```html
<!-- list.html -->
{% extends "base.html" %}
{% block title %}Nos pains · {{ super() }}{% endblock %}
{% block content %}<h1>Nos pains</h1>…{% endblock %}
```

- A block the page does not fill keeps the layout's text.
- `{{ super() }}` writes the layout's text of the block, in the page's.
- A layout may extend another (the site's frame, then a section's).
- Blocks are at the template's top or inside other blocks, not inside an
  `if` or a `for`. What a page writes outside its blocks is ignored.
- `{% endblock content %}` may name the block it closes.
- **The struct is the whole family's context**: the page's struct has
  the fields its layouts read (`menu` above, in every page's struct). A
  site's common fields are one struct, a field of each page's
  (`{{ site.menu }}`).

A block alone: `#[zeste::template("list.html", block =
"content")]` renders only `content`, for a request that replaces a piece
of the page (htmx).

## Includes {#include}

```html
{% include "footer.html" %}
```

The included template sees the variables where it is included (the
struct's fields, a loop's variable). Its path is a literal, relative to
the template, else to the folders.

## Macros {#macros}

A macro is a piece of template with arguments:

```html
<!-- macros.html -->
{% macro price(cents) -%}
<span class="price">{{ cents|euros }}</span>
{%- endmacro %}
```

```html
{% import "macros.html" as m %}
{{ m::price(bread.cents) }}
```

- Arguments by place, by name (`{{ m::field(name = "count", label =
  "Nombre") }}`), with defaults (`{% macro field(name, label = "") %}`),
  typed if needed (`{% macro row(n: u32) %}`).
- A macro of the same template is called without a prefix: `{{
  price(480) }}`.
- **A body given to a macro**: `{% call m::card("Pain") %}…{% endcall %}`,
  written where the macro says `{{ caller() }}`.

```html
{% macro card(title) %}
<section><h2>{{ title }}</h2>{{ caller() }}</section>
{% endmacro %}

{% call card("Seigle") %}<p>Farine de seigle, noix.</p>{% endcall %}
```

## Whitespace {#whitespace}

A tag leaves its line's spaces and line breaks in the page. A `-` inside
a tag's brace removes the spaces on its side, line breaks included:

```html
<ul>
{%- for b in breads %}
  <li>{{ b.name }}</li>
{%- endfor %}
</ul>
```

`{{- x -}}` the same for an expression. `~` leaves one space or line
break (`{%~ if x ~%}`), `+` keeps them where the rule says otherwise.
The rule of a template: `#[template(whitespace = "suppress")]`; of the
crate: `askama.toml`'s `whitespace`. HTML mostly does not care: it
matters for a text mail, or `<pre>`.

`{% raw %}{{ not a variable }}{% endraw %}` writes askama's own syntax
(a front end's template inside the page).

## Translated texts {#translated}

With zeste's feature `translate`, a template's texts come from the
crate's catalogues (`locale/<code>.po`). askama passes a Rust macro
written in an expression through as it is, so `tr!` goes straight into
the template. A field is written `self.x`, a loop's variable by its
name, and the text is escaped like any value:

```html
<h1>{{ tr!(self.lang, "The library") }}</h1>
{% for b in breads %}
  <p>{{ tr!(self.lang, "{n} bread left", "{n} breads left", n = b.left) }}</p>
{% endfor %}
<section>{{ tr!(self.lang, id = "home.opening")|safe }}</section>
```

The template's module imports `zeste::translate::tr`. Its struct holds
the language (`lang: Lang`, from `page.lang()`), or derives
`HasLanguage` so that the template can write `tr!(self, ..)`. A long
block is an id, its HTML written with `|safe`
([Translations](../translations.md#templates)).

## What the compiler checks {#checked}

| Mistake | When |
| --- | --- |
| a variable, a field, a method the struct does not have | `cargo build`: Rust's own error, at the template's line |
| a filter that does not exist, its arguments wrong | `cargo build` |
| a template file missing, an `extends` or `include` of one | `cargo build` |
| a tag not closed, a `block` in an `if`, an `else` out of place | `cargo build`, askama's sentence and the line |
| a `match` that misses a variant | `cargo build` |
| a `tr!` whose values or forms do not match its catalogues | `cargo build` ([Translations](../translations.md#checks)) |
| a type that is not `Display` written (`{{ maybe }}` on an `Option`) | `cargo build` |
| a `?` on an error, a filter that fails | run time: the 500 page |

`#[template(print = "code")]` prints the Rust askama writes, to read an
error that points at it.

## Rendering {#rendering}

`Html::of(template)` renders through `Display`. askama also gives
`template.render()` (a `String`, a `Result`), and `render_into` (into
a `fmt::Write`): a mail's body, a test that reads the HTML without a
server:

```rust
// crates/zeste/tests/pages_one.rs
let html = ListPage { menu: Fragment::default(), breads: vec![..] }.render().unwrap();
assert!(html.contains("<title>Nos pains · La boulangerie</title>"));
```

A template never waits: askama's are synchronous, and cannot read the
database nor the cache. What is slow is done by the handler before
(`.await`), and what is kept is a [fragment](cache.md#fragments).

## From Django's templates {#from-django}

| Django | askama |
| --- | --- |
| `{{ bread.name }}` | the same; a method is called: `{{ bread.price() }}` |
| `{{ name\|default:"—" }}` | `{{ name\|default("—") }}`: arguments in parentheses |
| `{% if a and not b %}` | `{% if a && !b %}` |
| `{% for x in xs %}…{% empty %}` | `{% for x in xs %}…{% else %}` |
| `forloop.counter`, `forloop.counter0`, `forloop.first`, `forloop.last` | `loop.index`, `loop.index0`, `loop.first`, `loop.last` |
| `{% cycle "odd" "even" %}` | `{{ loop.cycle(["odd", "even"]) }}` |
| `{% with total=xs\|length %}` | `{% let total = xs.len() %}` |
| `{% extends %}`, `{% block %}`, `{{ block.super }}` | the same, `{{ super() }}` |
| `{% include "x.html" with a=1 %}` | `{% include %}` (no `with`: a [macro](#macros) takes arguments) |
| a custom tag, `{% load %}` | a macro, a filter in `filters`, a method of the struct |
| `{% url "bread" slug %}` | a URL written by the handler (`page.url(..)`) and given |
| `{% trans %}`, `{% blocktrans %}` | the UI's words given by the handler ([Languages](languages.md#words)) |
| `{% csrf_token %}` | nothing: the origin is checked ([Forms](pages-and-forms.md#forms)) |
| `{% cache %}` | a [fragment](cache.md#fragments), made by the handler |
| `\|safe`, `{% autoescape off %}` | `\|safe`, `escape = "none"` |
| `\|date:"d/m/Y"` | `{{ date.strftime("%d/%m/%Y") }}`: jiff's method |
| `\|floatformat:2` | `{{ x\|fmt("{:.2}") }}` |
| a template loaded by name at run time | none: a template is a type |
