# Part 11: Two languages

The library opens in French as well. In this part, each page gets a URL
per language: English, the master, stays at the root, and French moves
under `/fr` with its own words (`/fr/livres`). The words of the
templates come from a gettext catalogue that a translator edits
([Translations](../translations.md)).

## The languages

The workspace's `Cargo.toml` names them, the master first:

```toml
[workspace.metadata.zeste]
app = "app"
crates = "crates"
# The site's languages, the master first: its URLs and its texts.
languages = ["en", "fr"]
```

The pages crate turns on the features `i18n` (a URL per language) and
`translate` (the texts):

```toml
# crates/catalog/catalog-pages/Cargo.toml
{{#include ../../site-project/steps/part11/crates/catalog/catalog-pages/Cargo.toml:9:10}}
```

The languages are an enum, checked against the list:

```rust
// crates/catalog/catalog-pages/src/lang.rs
{{#include ../../site-project/steps/part11/crates/catalog/catalog-pages/src/lang.rs:lang}}
```

The site's types now name it. `Pages` becomes `Pages<Lang>`, each
handler takes a `PageCall<Lang>`, and each page set says
`lang = Lang` and gives its path in each language:

```rust
// crates/catalog/catalog-pages/src/books/mod.rs
#[pages(
    model = Book,
    lang = Lang,
    path(En = "books", Fr = "livres"),
    // …
)]
```

```rust
// crates/catalog/catalog-pages/src/lib.rs
.page(
    Page::get("sign_in")
        .path(Lang::En, "sign-in")
        .path(Lang::Fr, "connexion")
        .to(account::sign_in),
)
```

A page whose path has no word to translate keeps `every_path` (the home
page, the feed). `zeste routes` shows each page in both languages:

```text
{{#include ../../site-project/out/p11-routes.txt:9:14}}
```

## The layout

Every template extends `base.html`, whose `<html lang>`, title and menu
now depend on the page's language. Each template's struct holds a
`Layout`: the page's language and the home page's URL in it. It derives
`HasLanguage`, so a template writes `tr!(self.layout, ..)`:

```rust
// crates/catalog/catalog-pages/src/layout.rs
{{#include ../../site-project/steps/part11/crates/catalog/catalog-pages/src/layout.rs:layout}}
```

```html
<!-- crates/catalog/catalog-pages/templates/base.html -->
{{#include ../../site-project/steps/part11/crates/catalog/catalog-pages/templates/base.html}}
```

## The texts in the templates

A template writes its texts in English, inside `tr!`, given the page's
language. askama passes the macro through as it is, so a field is
written `self.x` there:

```html
<!-- crates/catalog/catalog-pages/src/home.html -->
{{#include ../../site-project/steps/part11/crates/catalog/catalog-pages/src/home.html}}
```

The struct holds its layout (`layout: Layout::of(&page)`), and the
module imports the macro (`use zeste::translate::tr;`). Every template
of the site is written this way: a book's page, the forms (a macro's
label is `tr!(..)` too), the deletion, the sign-in page; a text built in
Rust (the reader's own page, the contact form's answer) is
`tr!(page, ..)`. The plural
(`"{n} book", "{n} books"`) chooses its form by each language's rule:
French says `0 livre`, English `0 books`.

The opening hours are a paragraph of HTML. They do not belong in the
template, so they are an **id**, `home.opening`, whose text is in the
catalogues. The master's catalogue, `locale/en.po`, holds the English
text, written by hand before the id is used: an id without its text
does not compile.

```po
# crates/catalog/catalog-pages/locale/en.po
{{#include ../../site-project/steps/part11/crates/catalog/catalog-pages/locale/en.po:4:}}
```

## The catalogue: `zeste messages`

`zeste messages` reads the crate's code and templates and writes a
catalogue per language. `-p` starts one for a crate that has none yet:

```text
{{#include ../../site-project/out/p11-messages.txt}}
```

```po
# crates/catalog/catalog-pages/locale/fr.po, as zeste messages writes it
{{#include ../../site-project/out/generated/p11/crates/catalog/catalog-pages/locale/fr.po:9:31}}
…
```

Each text gets an empty `msgstr` and its places (`#:`). The comment
`{# Translators: … #}` above a text becomes a line for the translator
(`#.`). The site already builds. A text not translated yet shows its
English, and `zeste check` lists it:

```text
{{#include ../../site-project/out/p11-check-untranslated.txt}}
```

## The translator's work

A translator fills the `msgstr`s, in Poedit or any editor, and leaves
"Add a book" for later:

```po
# crates/catalog/catalog-pages/locale/fr.po
{{#include ../../site-project/steps/part11-fr/crates/catalog/catalog-pages/locale/fr.po:92:125}}
```

The next build takes the file. Running `zeste messages` again changes
nothing, and `zeste check` now lists only what is left:

```text
{{#include ../../site-project/out/p11-check.txt}}
```

```text
{{#include ../../site-project/out/p11-home-fr.txt:13:}}
```

The list in French:

```text
{{#include ../../site-project/out/p11-books-fr.txt:13:31}}
```

A mistake in the catalogue is a compile error at the call, not a wrong
page. Examples are a translation that names a value the text does not
give (`{nombre}`), or a plural without its two French forms
([What is checked](../translations.md#checks)).

The tests of part 10 still pass: English kept its paths, and its
texts.
