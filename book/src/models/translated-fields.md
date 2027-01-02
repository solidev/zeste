# Translated fields

A product sold in France, Britain and Spain has its name in three
languages. zeste gives such a field **one real column per language**
(`name_fr`, `name_en`, `name_es`), chosen when the code compiles: no
table of translations beside, no JSON of every language. A query reads
the column of the language it wants, and falls back to the master's.

All of it is zeste's feature `i18n`: an application in one language
compiles none of it.

```toml
zeste = { version = "…", features = ["i18n"] }
```

Without it, `#[zeste::i18n]`, `#[derive(Languages)]` and `i18n = one` do
not compile, and say so: "translated fields and languages need zeste's
feature `i18n`". An API's request then reads no `Accept-Language`, the
cache's key holds no language, and `lang` is a parameter as any other.
[Pages](../pages/index.md) in several languages need it too
([Languages](../pages/languages.md)); a site in one language does not.

```rust
// crates/zeste/tests/i18n.rs
#[zeste::i18n]
#[derive(Debug, Clone, Model)]
#[model(table = "i18n_article")]
pub struct Article {
    pub id: ArticleId,
    #[i18n]
    #[column(max_length = 200)]
    pub title: String,          // title_fr: String, title_en: Option<String>, title_es: Option<String>
    #[i18n]
    #[column(unique, max_length = 50)]
    pub slug: String,           // each language's slug unique on its own
    #[i18n]
    pub body: Option<String>,   // every language nullable
    pub views: i32,
}

article.title(Lang::En)                      // the English, else the French
article.title([Lang::Es, Lang::En])          // the Spanish, else the English, else the French
article.title_only(Lang::Es)                 // the Spanish, or None
Query::<Article>::new()
    .filter(Article::i18n().title(langs).icontains("talc"))
    .order_by([Article::i18n().title(langs).asc()])  // COALESCE(title_es, title_en, title_fr)
```

## The languages {#languages}

The languages are the application's, written once in the workspace's
`Cargo.toml`, **the master first**:

```toml
[workspace.metadata.zeste]
app = "app"
languages = ["fr", "en", "es"]
```

A code is two to five lower-case letters (`fr`, `pt_br`). The macros
read the list when they expand: changing it rebuilds what uses it.

The application names its languages with an enum, checked against the
list:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
pub enum Lang { Fr, En, Es }        // pt_br would be PtBr
```

Its variants are the list's codes, in its order: a variant missing,
added or out of order does not compile. So code written per language
(`match lang { Lang::Fr => …, Lang::En => …, Lang::Es => … }`) is
exhaustive, and adding a language breaks the build until every such
`match` handles it. `Lang` implements
[`zeste::i18n::Language`](api:zeste::i18n::Language) (`code()`,
`index()`, `master()`, `parse("en")`), `Display` and `FromStr` (its
codes), and serde as its codes (`"en"`).

Several languages in the order they are preferred are a
[`Langs<Lang>`](api:zeste::i18n::Langs): each once, **the master always
last** (`[Es, En, Fr]`). One language converts into it, followed by the
master (`Lang::En` is `[En, Fr]`), and so does an array (`[Lang::Es,
Lang::En]`).

## The columns {#columns}

`#[zeste::i18n]` above the model's derives writes each field marked
`#[i18n]` as one column per language, before the derives see it:

- the **master's** column has the declared type (`title_fr: String`,
  `NOT NULL`);
- **every other language's** is nullable (`title_en: Option<String>`): a
  missing translation is `NULL`, and a new language needs no default;
- the field's attributes are copied to each column: its doc,
  `#[column(max_length = 200)]`, `unique` (one unique index per column:
  `NULL`s do not collide);
- a model's `#[index(..)]` that names a translated field is one per
  language (`#[index(on(title))]` is `on(title_fr)`, `on(title_en)`…).

A translated field is a text, `String` or `Option<String>`, or a stored
full-text vector ([below](#full-text)). Another type does not compile.

The columns are columns: `Article::title_en()` is a path as any other,
`zeste make` writes their migration, a serializer `fields = all` sends
them, an input writes them, each a text as any other (without the spaces
around it, held to its `max_length`, and `normalize` on the one it is
written on).

## Reading a translation {#reading}

On an object, each translated field has its accessors:

| | |
| --- | --- |
| `article.title(langs)` | the text of the first of `langs` that has one, the master's last: a `&str` (an `Option<&str>` for an optional field) |
| `article.title_only(lang)` | that language's text alone, no fallback: `None` when it is missing (what is left to translate) |

In a query, `Article::i18n()` holds the translated fields as
expressions:

| | |
| --- | --- |
| `Article::i18n().title(langs)` | a `Typed<String>`: `COALESCE(title_es, title_en, title_fr)` along `langs`; the master alone is its column. It filters, searches, orders and selects as any expression |
| `Article::i18n().search(term)` | a stored vector's search, over every language ([below](#full-text)) |

> **Why `Article::i18n().title(..)`, not `Article::title(..)`:** Rust has
> one name per item, and `article.title(langs)` is the object's method.
> The paths of the columns stay where they are, `Article::title_fr()`.

An empty text is a missing one: zeste writes `NULL` for `""` in every
language's column but the master's, on every write (`insert`, `save`,
`update`, a resource's), so the `COALESCE` stays plain.

## The status of a translation {#status}

Who wrote a translation, and is it still right? With
`#[zeste::i18n(status)]`, each language but the master has one more
column, `i18n_en`: a typed JSON that holds, per translated field, its
translation's status and when it was set
([`Entry`](api:zeste::i18n::Entry)).

```rust
// crates/zeste/tests/i18n.rs
#[zeste::i18n(status)]
#[derive(Debug, Clone, Model)]
#[model(table = "i18n_product")]
pub struct Product {
    pub id: ProductId,
    #[i18n]
    pub name: String,
    #[i18n]
    pub keywords: Option<String>,
}
// i18n_en: Json<ProductI18n>, `{"name": {"status": "reviewed", "at": "…"}}`
```

- **The statuses** ([`Status`](api:zeste::i18n::Status)): `auto` (a
  machine's, DeepL), `fuzzy` (doubtful), `reviewed`, `stale`. A field
  without an entry has a translation whose status nobody said.
- **`ProductI18n`** is written by the attribute: one member per
  translated field, an `Option<Entry>`. Its paths are typed
  (`Product::i18n_en().name().status()`), a misspelt field does not
  compile.
- **`stale`, set by zeste, per field**: a write that changes a master's
  text (`name_fr`) makes that field's entry `stale` in every language
  that has one. The other fields keep theirs: a change of the keywords
  does not stale the name. A write of the same text changes nothing, and
  a write that sets the entry itself keeps what it sets (a translation
  job writes `name_en` and its `auto` together).
- **Writing a translation does not set its status**: the application
  says which (`Entry::now(Status::Reviewed)` from an editor's form,
  `auto` from DeepL's job).

**What is shown.** Better the master's text than a bad translation: a
translation is read only when its status is accepted.
[`Accept`](api:zeste::i18n::Accept) is the set of statuses shown:
`Accept::only(&[Status::Reviewed])`, `Accept::all_but(&[Status::Stale])`
(and a translation without a status), `Accept::any()`. The application's
rule is every status but `stale`, unless it says another:

```rust
zeste::Application::new(..)
    .i18n_accept(Accept::only(&[Status::Reviewed]))
```

`article.title(langs)` and `Article::i18n().title(langs)` follow the
application's rule; `title_with(langs, accept)` on both takes another
(a back-office's preview: `Accept::any()`). In SQL each language but the
master is read through its status: `CASE WHEN COALESCE(i18n_en -> 'title'
->> 'status', 'none') IN ('auto', 'fuzzy', 'reviewed', 'none') THEN
title_en END`. `title_only` reads the text whatever its status.

The rule is one for the process: it is set when the application is
built.

## Full-text search per language {#full-text}

A stored `tsvector` made from translated fields is translated too: one
vector per language, each generated in its language's configuration
from its language's columns. The configurations are beside the
languages (`simple` for a language it does not name):

```toml
[workspace.metadata.zeste]
languages = ["fr", "en", "es"]
text_search = { fr = "french", en = "english" }
```

```rust
// crates/zeste/tests/i18n.rs
#[zeste::i18n]
#[derive(Debug, Clone, Model)]
#[model(table = "i18n_note")]
#[index(gin(search))]               // one GIN index per language
pub struct Note {
    pub id: NoteId,
    #[i18n]
    pub text: String,
    #[i18n]
    #[column(sql = "tsvector", generated = "to_tsvector('{config}', coalesce({text}, ''))")]
    pub search: TsVector,           // search_fr: to_tsvector('french', coalesce(text_fr, ''))…
}

Note::i18n().search("gares")                // every language, each in its configuration
Note::i18n().search_in(Lang::En, "station") // one
```

In the vector's `generated` SQL, `{config}` is the language's
configuration, `{lang}` its code, and `{text}` (any translated field's
name) its column. A search looks into every language, whatever the
request's: an automatic translation that finds a product does no harm,
and the page then shows what the rule accepts. A semantic search needs
nothing of this: a multilingual embedding model links the languages, and
one vector of the master's text serves them all.

## In the API {#api}

By default a serializer with `fields = all` sends every language's
column (`name_fr`, `name_en`, `name_es`): what a back-office reads and
writes, and an input writes them as plain fields.

A public page wants each field once, in the reader's language:
`i18n = one` answers each translated field under its name, read along
the request's languages (`ctx.langs()`), the master last, with the
application's rule on statuses:

```rust
#[zeste::serializer(model = Product, fields = all, exclude(i18n_en, i18n_es), i18n = one)]
pub struct ProductPage;            // { "id": 1, "name": "Talcum", "keywords": "poudre" }
```

The OpenAPI document describes `name` as the field (a text).

**The request's languages** are [`ctx.langs::<Lang>()`](api:zeste::api::Ctx::langs):
a [page](../pages/languages.md#handler)'s are its URL's language then the
master. An API's request reads its own once the application says its
languages:

```rust
Application::new("Products", "1")
    .api(/* … */)
    .languages::<Lang>()
    // Optional: the signed-in user's choice, from their profile.
    .user_language(|user| profile_of(user).map(|p| p.lang.clone()))
```

Each language once, in this order, the master last (and nothing after
it, its text being never missing):

1. `?lang=en`, a code of `Lang` (another is ignored);
2. the user's, as [`user_language`](api:zeste::api::Application::user_language) finds it;
3. `Accept-Language`, by its `q` (`en-GB` is `en` when `Lang` has no
   `en_gb`).

`GET /pages/1` with `Accept-Language: en-GB,en;q=0.8` answers
`"name": "Talcum"` and says `Content-Language: en`; `?lang=es` wins over
it. Without `.languages::<Lang>()`, an API's request has the master
alone. `lang` is a reserved parameter: a filter or an action's
parameter named `lang` does not compile. The OpenAPI document lists
`lang` (one of the codes) on every read. The [cache](../cache.md) keeps
an answer per language (its key holds `ctx.langs()`).

`ctx.with_langs(Lang::En)` gives a context in another language, what an
action does to answer in English whatever the request says.

**Search and ordering in one word.** A resource names the translated
field, not its columns:

```rust
// crates/zeste/tests/i18n.rs
#[search(i18n(Product::name()))]                       // name_fr, name_en, name_es: an OR
#[ordering(by(id, name_fr, name_en, i18n(name)), default("id"))]
pub struct Products;
```

- `?search=brillante` looks into every language's column (a search per
  column, as if each were written; a mode follows:
  `i18n(Product::name()), starts_with`). A search in every language is
  right: an automatic translation that finds a product does no harm.
- `?ordering=name` orders by **the request's first language, then the
  master**: `COALESCE(name_en, name_fr)` for an English reader,
  `name_fr` for a French one. Not the whole list (`es`, then `en`, then
  `fr`): a list that changes with each request is served by no index;
  two columns are. With statuses, the ordering reads the columns, not
  the rule (an unaccepted translation sorts where its text says).

**Indexes.** What a translated field's search and ordering read can be
indexed, one index per language:

```rust
#[zeste::i18n(status)]
#[derive(Debug, Clone, Model)]
#[model(table = "i18n_product")]
#[index(i18n_order(name))]      // (COALESCE(name_en, name_fr)), (COALESCE(name_es, name_fr))
pub struct Product { /* … */ }
```

| Reads | Index |
| --- | --- |
| `?ordering=name`, the master's reader | `#[index(name)]`: one per language's column, `name_fr`'s among them |
| `?ordering=name`, another language's reader | `#[index(i18n_order(name))]`: `<table>_name_en_order_idx` on `(COALESCE(name_en, name_fr))`, one per language but the master |
| `?search=` (`contains`) | no B-tree helps a `LIKE '%…%'`; a trigram index per column (zeste's feature `trigram`, `#[index(gin(name))]` written with its operator class), one per language |
| a full-text search | one `tsvector` per language and its GIN index ([above](#full-text)) |

The test asks PostgreSQL for its plan: the English ordering reads
`i18n_product_name_en_order_idx`. `zeste make` writes the indexes as any
other.

## Adding a language {#adding-a-language}

1. Add its code to `languages` (`"de"`), and its configuration to
   `text_search` if it has one.
2. `cargo build`: the enum (`Lang`) does not compile until it has the
   new variant, then every `match` on it until each handles it.
3. `zeste check` says the migrations are missing: every translated
   field has a new column (and a model with statuses an `i18n_de`).
4. `zeste make` writes them, one migration per domain: nullable columns,
   no default needed; `zeste migrate` applies them.

Removing a language drops its columns the same way. Changing the master
moves the `NOT NULL` to the new master's columns: the migration fails on
rows whose new master's text is missing, which are filled first.

## Coming from Django

`zeste inspect` proposes a translated field for the columns
django-modeltranslation made (`title_fr`, `title_en`): see
[Starting from a database](../inspect.md#applying-it).

| django-modeltranslation | zeste |
| --- | --- |
| `TranslationOptions.fields = ("title",)` | `#[i18n]` on the field, `#[zeste::i18n]` on the model |
| `settings.LANGUAGES`, `MODELTRANSLATION_DEFAULT_LANGUAGE` | `[workspace.metadata.zeste] languages`, the master first |
| `title_en`, `title_fr` columns | the same |
| `article.title` (the active language, with fallbacks) | `article.title(langs)`: the languages said, the master last |
| `MODELTRANSLATION_FALLBACK_LANGUAGES` | the order of `Langs` |
| `LocaleMiddleware` (`Accept-Language`, the user's language) for an API | `Application::languages::<Lang>()`, `user_language`, `?lang=` |
| a translation table and its statuses (a `Translation` model) | `#[zeste::i18n(status)]`, a typed JSON per language |

## Not yet

- `zeste inspect` proposing `#[i18n]` for columns named `title_fr`,
  `title_en`.
