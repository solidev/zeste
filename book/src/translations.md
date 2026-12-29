# Translations

A site's words and an API's messages, in the reader's language. The
code is written in one language, the **master**. A translator writes
the other languages in gettext's `.po` files, as Django's are written,
and never touches the code. zeste reads those files **when the crate
compiles**: each text becomes a `match` on the language, over texts
compiled into the binary. Nothing is loaded when the program runs, and
no lookup can miss.

```rust
tr!(lang, "Ingredients")                                   // a text: &'static str
tr!(lang, "Hello {name}", name = user.name)                // a value: String
tr!(lang, "{n} bread left", "{n} breads left", n = count)  // a plural
tr!(lang, ctx = "month", "May")                            // a context
tr!(lang, id = "home.intro")                               // a long text, kept in the .po files
```

```html
<h1>{{ tr!(self.lang, "Ingredients") }}</h1>               <!-- in an askama template -->
```

This page covers the code's texts. A model's data in several languages
is something else: [translated fields](models/translated-fields.md), a
column per language. The language of a page comes from its URL
([Languages](pages/languages.md)). The language of an API request comes
from `?lang=`, the user's own setting or `Accept-Language`
([Translated fields](models/translated-fields.md#api)).

## Turning it on {#feature}

```toml
zeste = { version = "…", features = ["translate"] }          # needs i18n, turned on with it
```

```toml
# the workspace's Cargo.toml: the master first
[workspace.metadata.zeste]
languages = ["en", "fr"]
```

The application's languages are an enum checked against that list
(`#[derive(Languages)]`, [Languages](pages/languages.md#feature)).

## The catalogues {#catalogues}

Each crate keeps its translations beside its `Cargo.toml`, as each
Django app does:

```text
crates/catalog/catalog-pages/
  Cargo.toml
  locale/
    fr.po        the French of every text of the crate
    en.po        the master's (English) file: the ids' texts only
  src/…        the code, and the pages' templates beside it
  templates/…  what the pages share
```

There is one file per language of `languages`, apart from the master.
Each file is a gettext catalogue: `msgid` is the master's text and
`msgstr` its translation. It also holds `msgctxt` (a context),
`msgid_plural` and `msgstr[0]`, `msgstr[1]`… (a plural), and the
header's `Plural-Forms`:

```po
msgid ""
msgstr ""
"Language: fr\n"
"Plural-Forms: nplurals=2; plural=(n > 1);\n"

#. the heading of the newest books.
#: templates/home.html:7
msgid "New on the shelves"
msgstr "Nouveautés"

msgid "{n} book"
msgid_plural "{n} books"
msgstr[0] "{n} livre"
msgstr[1] "{n} livres"
```

- `#, fuzzy` marks a translation to review. It counts as missing, as
  gettext counts it.
- `#~` marks an entry the code no longer has. It is ignored, and its
  translation is kept in case the text comes back.
- A crate written in another language than the application's master
  says which one: `[package.metadata.zeste] source_language = "en"` in
  its `Cargo.toml`, which makes it a [library](#libraries), matched by
  code.
- Poedit, Weblate, Crowdin and any text editor can edit these files.
  When a file changes, the next `cargo build` rebuilds that crate only.

## `tr!` {#tr}

```rust
// crates/zeste-translate/tests/tr.rs (the master is French there)
use zeste::translate::tr;

assert_eq!(tr!(En, "Ingrédients"), "Ingredients");
assert_eq!(tr!(Fr, "Ingrédients"), "Ingrédients");          // the master's text
assert_eq!(tr!(En, "{a} puis {b}", a = 1, b = 2), "2 after 1");
assert_eq!(tr!(En, ctx = "mois", "Mai"), "May");
```

- **Values** are named, written `{name}` as in `format!`, and given
  after the text (`name = expression`). A translation may put them in
  another order. Without values the result is a `&'static str`; with
  values it is a `String`. `{{` writes a brace.
- **A plural** gives the master's two forms. Its count is the value
  named `n` (or `count`), any integer. Each language chooses its form by
  its file's `Plural-Forms`, which the macro turns into Rust: French
  says `0 livre`, English `0 books`, Polish has three forms.
- **A context** (`ctx = "month"`) separates two equal texts that
  translate differently: `May` the month, `may` the verb.
- **`lang`** is anything that says a language
  ([`HasLanguage`](api:trait@zeste::translate::HasLanguage)): the languages'
  enum, a page's `&PageCall<Lang>`, an API request's `&Ctx` (its first
  language), a reference to any of them, or a struct that derives
  `HasLanguage` (below).

### Long texts by id {#ids}

A paragraph, a page's introduction or a block of HTML does not belong in
the code. Give it an **id** and write its text in the catalogues, the
master's included:

```rust
tr!(lang, id = "home.opening")
tr!(lang, id = "home.welcome", name = user.name)            // with values
```

```po
# locale/en.po, the master's: it holds the ids, and nothing else
msgid "home.opening"
msgstr ""
"<p>The library is open from Tuesday to Saturday, ten to six.</p>\n"
"<p>Members borrow three books at a time, for three weeks.</p>"
```

- The form tells which it is: `id = ".."` is an id, a bare literal is a
  text. Nothing is guessed from the string.
- An id is a dotted name (`home.opening`, `[a-z0-9_]` between the
  dots). A text written as an id does not compile.
- If an id is missing from the master's file, or empty there, the crate
  does not compile, because there is no text to fall back to. So the
  developer writes the master's text in `locale/<master>.po` first, then
  uses the id. `zeste messages` adds its places.
- **A counted id** (`tr!(lang, id = "loans.late", n = count)`,
  `#[msg(id = "loans.late", count = n)]`) is a long text with a plural's
  forms: its entry in each catalogue, the master's included, has
  `msgid_plural` (the id again) and a `msgstr[N]` per form of the file's
  `Plural-Forms`, so Polish or Russian get all of theirs. `zeste messages`
  writes it with that shape.

  ```po
  msgid "loans.late"
  msgid_plural "loans.late"
  msgstr[0] "You have {n} book late. Please bring it back."
  msgstr[1] "You have {n} books late. Please bring them back."
  ```
- In a template, HTML needs `|safe`:
  `{{ tr!(self.lang, id = "home.opening")|safe }}`. The text is the
  developer's file, not a user's.

## A library's catalogue {#libraries}

A crate built for other workspaces (a plugin, zeste's own crates) cannot
know the languages of the application that will use it. It says the
language it is written in, which makes it a **library**:

```toml
# its Cargo.toml
[package.metadata.zeste]
source_language = "en"
```

Its catalogues are then the `locale/<code>.po` files it has, matched by
**code** (`"fr" => …`) rather than by place in a `languages` list.
A language it does not translate shows its master's text, without an
error, because the library cannot know which languages an application
will ask for. An application's own crates stay matched by place, with
every language checked when they compile. `lang` gives its code through
[`HasLanguage::language_code`](api:trait@zeste::translate::HasLanguage)
(`""` for a request of an application without languages: the library's
master).

```rust
// crates/zeste-translate/tests/library.rs: a library in English with
// its French, used from an application in fr, en and es
assert_eq!(greeting(Lang::Fr, "Ada"), "Bonjour Ada");
assert_eq!(greeting(Lang::Es, "Ada"), "Hello Ada");        // not translated: its master's
```

## Translating a library {#libraries-translated}

A library translates what it can: zeste ships English and French. An
application adds another language, or replaces one of a library's
sentences, **from its own crate**, without touching the library (as a
Django project's `LOCALE_PATHS` come before Django's own catalogues):

```text
app/locale/zeste-api/es.po        zeste's messages in Spanish (zeste has en, fr)
app/locale/zeste-api/fr.po        only the sentences the application changes
app/locale/zeste-auth/es.po      zeste-auth's
app/locale/my-plugin/es.po       a plugin's
```

```rust
// app/src/lib.rs
zeste::Application::new("Library", env!("CARGO_PKG_VERSION"))
    .translations(zeste::translate::libraries!())   // its locale/<library>/<code>.po
```

```text
$ zeste messages --library zeste-api --lang es      # every sentence of zeste-api, msgstr empty
app: locale/zeste-api/es.po: created
```

- `libraries!()` reads the files **when the application compiles**. It
  checks their syntax, that each translation names only its text's
  values, and that each plural has its language's forms. It writes them
  as a table.
- A library's text is written from the application's table first, in
  the request's language, then from the library's own catalogue, then in
  the library's master. The table is the application's: a request's
  context or a page's call brings its own
  ([`HasLanguage::translations`](api:trait@zeste::translate::HasLanguage)),
  so two applications in one process (tests in parallel) keep theirs. A
  bare languages' enum, with no application at hand (a job), reads the
  process's default: the first application's.
- **A value's format** is the library's: `{n:>3}` in its text is
  formatted by the library, and the application's translation places
  it as it comes. A translation that writes it otherwise (`{n}`) does
  not build: "a translation keeps its text's format".
- **Each library lists its texts** in `locale/<crate>.pot`. `zeste
  messages` writes that file in the library's repository. The library's
  build refuses a call whose text is not in it, and
  `zeste::translate::catalogue!(pub static CATALOGUE);` writes, beside
  the static, a test that the list is exactly the code's texts: a text
  the code lost, or one added without `zeste messages`, fails the
  library's `cargo test` ("run `zeste messages -p <crate>`";
  `ZESTE_BLESS=1` writes it). `zeste messages --check` says the same
  without writing, for a CI. The list reads the crate's usual folders
  (`src/`, `tests/`, `examples/`, `benches/`, `build.rs`, templates), and
  holds the texts only: the notes for translators stay in the library's
  own `.po` files. The library registers its list with the
  application: zeste's messages always, zeste-auth when it is installed,
  a plugin with `setup.catalogue(&CATALOGUE)`.
- **`zeste check`** holds the application's files to those lists: a
  `msgid` the library no longer has (a sentence removed or reworded by
  an update of the library, now ignored), a plural for a text that is
  not one, the texts left untranslated, and the application's languages
  a library translates nowhere. An update of zeste that rewords a
  sentence is seen there, not by a reader.

```rust
// crates/zeste-translate/tests/libraries.rs: locale/zeste-api/es.po, fr.po
assert_eq!(Msg::NotFound.text(Code("es")), "No encontrado.");     // added
assert_eq!(Msg::Required.text(Code("fr")), "Obligatoire.");        // replaced
assert_eq!(Msg::NotFound.text(Code("fr")), "Pas trouvé.");         // zeste's own
```

## Messages as types: `#[derive(Translate)]` {#derive}

An application's messages (an API's errors, a mail's subjects, a site's
words) can be an enum with one variant per message. Its fields are the
values:

```rust
// crates/zeste-translate/src/lib.rs
use zeste::translate::Translate;

#[derive(Translate)]
enum Stock {
    /// What a translator reads, as `#.` in the catalogues.
    #[msg("Ingrédients")]
    Title,
    #[msg("{n} pain restant", plural = "{n} pains restants")]
    Left { n: u32 },
    #[msg(id = "accueil.bienvenue")]
    Welcome { name: String },
}

assert_eq!(Stock::Left { n: 2 }.text(Lang::Es), "2 panes restantes");
```

`#[msg(..)]` takes `plural = "…"`, `count = field` (otherwise the field
`n` or `count`), `ctx = "…"`, or `id = "a.b"` in place of the text. A
struct carries one `#[msg]` above it. `text(lang)` returns a
`Cow<'static, str>`, borrowed when the text has no value. The checks are
`tr!`'s, except that a field no text names is allowed: it is data, not a
mistake. An enum that derives `Translate` converts into an error's
[`Message`](api:zeste::api::Message): `ApiError::field(field,
LoanError::Out)` is answered in the request's language
([zeste's own messages](messages.md#application)).

## Choices' labels {#choices}

With the feature, each label of a `#[derive(TextChoices)]` is a text of
the crate's catalogue:

```rust
// crates/zeste-translate/tests/choices.rs (the master is French there)
#[derive(Debug, Clone, PartialEq, Eq, TextChoices)]
pub enum Status {
    #[choice("open", "Ouvert")]
    Open,
    #[choice("cancelled", "Annulé", ctx = "réservation")]
    Cancelled,
    // …
}

assert_eq!(Status::Open.label(), "Ouvert");                // the master's
assert_eq!(Status::Open.label_in(Lang::En), "Open");
```

`label_in(lang)` takes anything that says a language, as `tr!` does. A
label not translated shows the master's, and `zeste check` lists it.
`ctx = ".."` separates two equal labels that translate differently.
There is no automatic context: as in Django, the same label is
translated once. `zeste messages` reads the labels. The API still sends
values, not labels.

## In templates {#templates}

askama passes a Rust macro written in an expression through as it is,
so `tr!` works in a template with no extra step. A field is written
`self.x` inside the macro, and a loop's variable by its name. The text
is escaped like any other value:

```html
<!-- book/site-project/steps/part11/crates/catalog/catalog-pages/src/home.html -->
<h1>{{ tr!(self.layout, "The library") }}</h1>
<p>{{ tr!(self.layout, "{n} book", "{n} books", n = self.books) }}, {{ tr!(self.layout, "{n} lent", "{n} lent", n = self.lent) }}.</p>
{# Translators: the heading of the newest books. #}
<h2>{{ tr!(self.layout, "New on the shelves") }}</h2>
<section>{{ tr!(self.layout, id = "home.opening")|safe }}</section>
```

There, each page's struct holds a `layout: Layout` (the page's language
and its home's URL, which `base.html` reads too), and `Layout` derives
`HasLanguage`. The template's module imports the macro (`use
zeste::translate::tr;`).
A struct that holds its page or its language can derive `HasLanguage`,
and a template then writes `tr!(self, ..)`. The field it uses is the one
marked `#[language]`, else `lang`, else `page`:

```rust
// crates/zeste-translate/tests/templates.rs
#[derive(Template, HasLanguage)]
#[template(path = "shelf.html")]
struct Shelf<'a> {
    page: &'a PageCall<Lang>,
    lefts: Vec<u32>,
}
```

There is no `{% translate %}` block tag: askama has no custom tags. A
long block of a template is an [id](#ids).

## `zeste messages` {#messages}

Django's `makemessages`. It gathers the texts of the code into the
catalogues:

```text
$ zeste messages -p catalog-pages        # starts the crate's locale/
catalog-pages: locale/fr.po: created
catalog-pages: locale/en.po: 0 new, 0 gone
$ zeste messages                          # every crate that has a locale/ folder
```

- It reads every target of the crate (the library, binaries, `tests/`,
  `examples/`, benches, `build.rs`) for `tr!(..)` and `#[msg(..)]` (a call
  inside another macro is found too), and its templates (`templates/`,
  the folders its `askama.toml` names, and the templates beside the Rust:
  the files under `src/` with a template's extension, `html`, `txt`…)
  for `tr!(..)`.
- A new text gets an empty `msgstr` (as many forms as the file's
  `Plural-Forms` asks), and its places as `#:` comments. A
  `// Translators: …` comment just above a call, a
  `{# Translators: … #}` in a template, or a message's doc comment
  becomes a `#.` line, which the translator reads.
- Translations are kept. A text the code no longer has is marked `#~`.
  A new id goes into the master's file with an empty `msgstr` and the
  note "An id: write the master's text here."
- A new file gets its language's usual `Plural-Forms`. The translator
  may change it; the file's header is what counts.
- Running it twice changes nothing: a file is written only when its
  text changes.

## What is checked {#checks}

When the crate compiles, at the call:

| Mistake | Said |
| --- | --- |
| a value the text or a translation names, not given | `` `{name}` is in the text, and no value gives it `` |
| a value no text names | `` the value `x` is in no text `` |
| a plural without its count, or a count that is not an integer | `` a plural is counted by a value named `n` or `count` `` |
| a translation without as many forms as its `Plural-Forms` says | `` the `es` translation of `…` has 1 form, and the `Plural-Forms` of locale/es.po says 2 `` |
| a plural's entry for a text that is not one (or the reverse) | `` `…` is not a plural, and its entry in locale/en.po (line 12) is `` |
| an id missing from the master's file, or empty there | `` the id `home.intro` is not in locale/en.po, the master's (`en`) `` |
| a text written as an id | `` `Home intro` is not an id: an id is a dotted name `` |
| a `.po` that does not parse | its file, line and why |
| `lang` that says no language | `` `&str` does not say a language `` |

**A missing translation** (absent, empty or fuzzy) shows the master's
text, so a developer who adds a text can build before the translator
has written it. `zeste check` lists each one, per crate and language:

```text
warning: translations: catalog-pages: 1 text not translated into `fr` (locale/fr.po), its master's shown: "Add a book"; `zeste messages`, then a translator
```

A release can make these errors instead:
`[workspace.metadata.zeste] translations = "strict"`. A missing
translation then fails the build.

## A translator's work {#translator}

1. The developer writes texts in the code (`tr!`, `#[msg]`) and runs
   `zeste messages`.
2. The translator opens `locale/fr.po` in Poedit, writes the empty
   `msgstr`s, and reviews the `fuzzy` ones.
3. `cargo build` takes the new file. `zeste check` lists what is still
   untranslated.

The site tutorial does all of this in its last part:
[11. Two languages](site/part11-languages.md).

## Django, for the comparison {#django}

| Django | zeste |
| --- | --- |
| `gettext("…")`, `_("…")` | `tr!(lang, "…")` |
| `ngettext(s, p, n)` | `tr!(lang, s, p, n = ..)` |
| `pgettext(ctx, "…")` | `tr!(lang, ctx = "..", "…")` |
| `gettext_lazy` on messages | `#[derive(Translate)]` |
| `"%(name)s"` | `{name}` |
| `{% translate %}`, `{% blocktranslate %}` | `{{ tr!(self.lang, ..) }}`; a long block is an id |
| `locale/fr/LC_MESSAGES/django.po`, per app | `locale/fr.po`, per crate |
| `makemessages` | `zeste messages` |
| `compilemessages` | `cargo build` |
| a missing translation shows the source, silently | the master's text, and a `zeste check` line (an error under `strict`) |
| a misspelt `%(nam)s` raises when the page is shown | a compile error |
