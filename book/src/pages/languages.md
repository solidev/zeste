# Languages

A site in several languages has **a URL per language**: the master at
the root, every other language under its code. A page's language is its
URL's, nothing else: no cookie, no redirection by `Accept-Language`. One
URL is one page, the same for every reader, which a shared cache and a
search engine want.

```text
GET /ingredient-cosmetique/talc      → the French page (the master)
GET /en/cosmetic-ingredient/talc     → the English page
GET /es/ingrediente/talc             → the Spanish page
GET /en/nothing                      → the 404 page, in English
```

The code is zeste's test of a site in three languages,
`crates/zeste/tests/pages.rs`.

## Turning it on {#feature}

```toml
zeste = { version = "…", features = ["pages", "i18n"] }
```

```toml
# the workspace's Cargo.toml: the master first
[workspace.metadata.zeste]
languages = ["fr", "en", "es"]
```

```rust
// crates/zeste/tests/pages.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
pub enum Lang {
    Fr,
    En,
    Es,
}
```

The enum is the application's languages, checked against the list
([Translated fields](../models/translated-fields.md#languages)). The
site's types name it: `Pages<Lang>`, `Page<Lang>`, `PageCall<Lang>`.
Without `i18n`, a site has one language and names none
([A first site](first-site.md)).

| | One language | Several (`i18n`) |
| --- | --- | --- |
| features | `pages` | `pages`, `i18n` |
| the site | `Pages` | `Pages<Lang>` |
| a handler | `async fn(page: PageCall)` | `async fn(page: PageCall<Lang>)` |
| a page's path | `.every_path("pain/{slug}")` | `.path(Lang::Fr, "…").path(Lang::En, "…")`, or `.every_path(..)` for a path with no word |
| `page.lang()` | `OneLanguage` | the URL's language |
| `page.ctx.langs()` | (not there) | the page's language, then the master |
| `page.alternates()` | the page itself | the page in every language |
| the 404 of a path no page serves | the site's | in the language of the path's prefix |

**zeste's own sentences on a site of one language** (a field required, a
page not found, a JSON error, one answered before the page, as a token
refused) are in the request's language, as on the
API: among the application's languages
([`Application::languages`](api:zeste::Application::languages)), its
user's, then its `Accept-Language`, the master last. So a site in
French alone, in an application whose languages are `["fr"]`, says
them in French without a language type of its own; `tr!(page, ..)`
reads the same language. Without `Application::languages`, they stay
in English, zeste's master.

## A path per language {#paths}

```rust
// crates/zeste/tests/pages.rs
fn site() -> Pages<Lang> {
    Pages::new()
        .page(Page::get("home").every_path("").to(home))
        .page(
            Page::get("ingredient")
                .path(Lang::Fr, "ingredient-cosmetique/{slug}")
                .path(Lang::En, "cosmetic-ingredient/{slug}")
                .path(Lang::Es, "ingrediente/{slug}")
                .to(ingredient),
        )
        .page(Page::get("numbered").every_path("n/{n}").to(numbered))
        .not_found(not_found)
}
```

- Each language says its path, **after the language's prefix**: `""` is
  the language's root (`/`, `/en`, `/es`).
- `every_path("n/{n}")` gives the same path to every language: a number,
  a code, no word to translate.
- The segments are the same in every language (`{slug}` in each): a URL
  is written in another language with the same values. `zeste check`
  refuses a path with other segments.
- A language a page names no path in is served at the **master's**
  path, under its prefix (`/es/pain/{slug}` until Spanish has its
  words): `zeste check` warns of it, a word forgotten or a path that could
  say `every_path`. A page without the master's path is refused.
- **Prefixes**: the master at the root, another at `/<code>`;
  [`Pages::prefix(Lang::En, "/english")`](api:zeste::pages::Pages::prefix)
  says another (`""` puts a language at the root, for a site whose
  master is elsewhere).

### When every language has a prefix {#root}

```rust
// crates/zeste/tests/pages_root.rs
fn site() -> Pages<Lang> {
    pages().prefix(Lang::Fr, "/fr")
}
```

No page is at `/` then: zeste sends each visitor from there to the home
(the page of path `""`) of their language, with a 302:

1. the one they chose on the site ([below](#menu));
2. the user's, when they are signed in and the application has a
   [`user_language`](api:zeste::Application::user_language);
3. the browser's (`Accept-Language`);
4. the master: what a search engine gets, as most send no header.

A language without a home is passed over. Only `/` does this: the URL of
any other page says its language, whoever asks. The answer is never kept
by a shared cache. A route of the application at `/` comes first, for a
rule of your own; without any home, `zeste check` warns that nothing
answers `/`.

### A language menu {#menu}

```html
<a href="{{ page.switch_url(lang) }}" rel="nofollow">Français</a>
```

[`switch_url`](api:zeste::pages::PageCall::switch_url) is this page in
another language. When `/` sends to a language, following the link is a
choice that `/` remembers: the URL ends with `?set-lang`
(`/fr/i/talc?set-lang`), zeste answers a cookie (`zeste_lang`, for a
year) and sends to the page itself. It works without JavaScript, and a
kept page never carries a cookie. On a site with a language at the root,
`switch_url` is the page's plain URL.

- For a page with a slug per language, add `?set-lang` to the URL you
  write with `url_in`.
- On an error page, it is the home in that language.
- The `hreflang` links stay the plain URLs of `alternates()`.

> **Behind a cache.** The browser sends the cookie with every page. Some
> caches, Varnish by default, keep nothing for a request that has one:
> have it ignore `zeste_lang` but for `/`.

## In the handler {#handler}

```rust
// crates/zeste/tests/pages.rs
async fn ingredient(page: PageCall<Lang>) -> Result<Html, PageError> {
    let slug: String = page.segment("slug")?;
    if slug == "missing" {
        return Err(PageError::NotFound);
    }
    Html::of(IngredientPage {
        lang: page.lang().code(),
        word: Word::Ingredient.in_(page.lang()),
        name: format!("<{slug}>"),
        home: page.url("home", &[]),
        alternates: page.alternates(),
    })
}
```

| | |
| --- | --- |
| `page.lang()` | the page's language (`Lang::En`); `.code()` is `"en"` (the template's `<html lang>`) |
| `page.url("home", &[])` | a page's URL **in this page's language** (`/en`) |
| `page.url_in(Lang::Fr, "ingredient", &[("slug", &"talc")])` | in another language |
| `page.switch_url(Lang::Fr)` | this page in another language, for a [language menu](#menu) |
| `page.alternates()` | `(code, URL)` of this page in every language, its segments as they are |
| `page.ctx.langs::<Lang>()` | the page's language, then the master: what translated fields read |

```html
<html lang="{{ lang }}">
<head>
{% for (code, url) in alternates %}
  <link rel="alternate" hreflang="{{ code }}" href="{{ url }}">
{% endfor %}
</head>
```

## The UI's words {#words}

A button, a title, a sentence of the page: the words of the site, not
of its data. With zeste's feature `translate`, the template writes them
in the master's language and a translator writes the others in the
crate's `locale/<code>.po`, read when it compiles
([Translations](../translations.md)):

```html
<h1>{{ tr!(self.lang, "Ingredient") }}</h1>
<p>{{ tr!(self.lang, "{n} bread left", "{n} breads left", n = self.left) }}</p>
```

A value, a plural form or an id that does not match the catalogues does
not compile. A translation not written yet shows the master's word, and
`zeste check` lists it (`translations = "strict"` makes it an error).
The site tutorial turns its library into two languages this way
([11. Two languages](../site/part11-languages.md)).

Without the feature, the words are the application's own code: **an
enum of them and an exhaustive `match` per language**. A language added
to the list then breaks the build until every word has it, but the
translations are Rust that a translator must edit:

```rust
// crates/zeste/tests/pages.rs
#[derive(Clone, Copy)]
enum Word {
    Ingredient,
}

impl Word {
    fn in_(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Word::Ingredient, Lang::Fr) => "Ingrédient",
            (Word::Ingredient, Lang::En) => "Ingredient",
            (Word::Ingredient, Lang::Es) => "Ingrediente",
        }
    }
}
```

A template is given its words: one field per word, or a struct of the
page's words built by the handler, or the language and a method of the
template's struct (`{{ word(Word::Ingredient) }}` with `fn word(&self,
w: Word) -> &str { w.in_(self.lang) }`). Many words are often several
modules, one per part of the site.

A sentence with values is a function, its order the language's:

```rust
fn breads_left(n: usize, lang: Lang) -> String {
    match lang {
        Lang::Fr => format!("Il reste {n} pain{}", if n > 1 { "s" } else { "" }),
        Lang::En => format!("{n} loa{} left", if n == 1 { "f" } else { "ves" }),
        Lang::Es => format!("Quedan {n} panes"),
    }
}
```

## Translated fields in a page {#fields}

A model's [translated fields](../models/translated-fields.md) read in
the page's language: `page.ctx.langs()` is that language then the
master, and a serializer's `i18n = one` or a query's
`Article::i18n().title(langs)` follows it.

```rust
let langs = page.ctx.langs::<Lang>();
let query = Query::<Article>::new().filter(Article::id().eq(id));
let article = page.ctx.db.first(&query).await?.ok_or(PageError::NotFound)?;
let title = article.title(&langs);               // the page's language, else the master
```

**A slug per language** (`talc`, `talco`): the page finds its object by
the slug of its language, and writes its alternates itself, each
language's URL with that language's slug:

```rust
let alternates: Vec<(&str, String)> = Lang::ALL
    .iter()
    .filter_map(|lang| {
        let slug = article.slug_only(*lang)?;     // no slug: no page in that language
        Some((lang.code(), page.url_in(*lang, "article", &[("slug", &slug)])))
    })
    .collect();
```

## The language of an error {#errors}

A path no page serves is the 404 page in the language of its prefix:
`/en/nothing` in English, `/nothing` in the master. An error page's
`PageCall` has that language, its `url` writes links in it
([Error pages](errors.md)).

## Kept per language {#cache}

A kept page's key is its path, so its language: `/en/…` and `/…` are
two entries. A fragment's key holds the page's language
([Kept pages and fragments](cache.md)).
