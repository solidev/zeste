# How the book is written

This file is for the people (and the agents) who write the book. It is not
part of the book itself.

## Who reads it

A developer who knows Django and Django REST framework well, and who knows
Rust well enough to read it, but who is not an expert in macros or async
Rust. English may not be their first language.

They come with Django reflexes: "where is my `Meta.ordering`?", "how do I
write `get_queryset`?", "where did the signals go?". The book should
answer those questions where they arise.

## The promise the book carries

zeste promises that a mistake is found before production. An application
that builds, and whose checks pass, fails in production only for what
the data decides: a value already taken, a row that is not there, what a
client sends. The book says so, and says where each mistake is found.

A mistake is found at one of three moments:

| Level | When | Who sees it |
| --- | --- | --- |
| L1, compile time | `cargo build` | the developer, at the line |
| L2, check time | `zeste check`, the tests `zeste new` writes, `zeste verify` | the developer or the CI, before a deployment |
| L3, run time | a request, a job | a user, or a log line |

L1 and L2 together are **the contract**: the developer's part is to run
them. The tutorial and "Starting" say it in full; other chapters link
to it.

When a page describes a feature, it says the level of each mistake one
can make with it:

- An L1 mistake is shown with the message the compiler gives. Quote it
  as the `compile_fail` blocks of `crates/zeste-core/src/*_checks.rs` freeze it
  (`crates/zeste/tests/errors.rs`), word for word.
- An L2 mistake is shown with what `zeste check`, `zeste dbcheck` or the
  tests print.
- An L3 mistake is the data's, or an escape hatch whose name says it is
  unchecked (`raw`, `unchecked`, `query_sql`). Say which, and what the
  client is answered.

Never write "this compiles but fails when…" of a mistake zeste catches
earlier. When the code moves a mistake from L3 to L1, the page loses its
"Watch out" box and gains the error.

## The three kinds of pages

The book follows the Django documentation's split:

1. **The tutorial** (`tutorial/`): one small project, built step by step,
   from `zeste new` to a tested API. Every command and every answer shown
   was really run. It teaches; it does not list every option.
2. **The topic guides** (every other chapter): one subject each. They
   explain what a feature is for, show it working, then give the details.
3. **Reference** material: the tables of options, at the end of each topic
   guide, under a `## Reference` heading, and the rustdoc of the crates.

## The shape of a topic guide

1. **An opening of a few sentences**: what problem the chapter solves, and
   what the Django equivalent is. Name the Django concept explicitly
   (`ModelSerializer`, `get_queryset`, `django-filter`'s `FilterSet`…).
2. **A first, complete, small example**, with its `use` lines and a
   comment saying which file it comes from (`// sample/crates/fleet/...`).
   Then show what it does: the HTTP request and the JSON answer, or the
   SQL it runs.
3. **Then one idea per section**, from the most common case to the rare
   one. Each section says what the feature is, why one would want it,
   shows it, and says what happens at the edges (errors, empty values).
4. **"Coming from Django" notes** where zeste differs from what a Django
   developer expects:

   > **Coming from Django:** there is no `Meta.ordering`. A resource says
   > its default ordering with `#[ordering(.., default("name"))]`.

5. **A `## Reference` section** at the end, with the complete tables of
   attributes and options. Nothing that the old page said is lost: rare
   details move down here rather than disappear.

Long chapters may use `### Going further` sub-sections for the advanced
cases, so a first reading can stop before them.

A chapter too long for one page becomes a folder (`models/`, `queries/`):

- `index.md` stays **short**: what the chapter is about, the Django
  equivalent, and a table of its pages. Nothing a reader must know goes
  there, since readers skip introductions.
- The **first sub-chapter is "A first …"** (`first-model.md`,
  `first-query.md`): one complete example, and the ideas every other page
  builds on.
- One page per subject after that, and a `reference.md` last.

## Sentences

- Write full sentences, with a subject and a verb. Not: "Every field an
  `Option`: what was not asked, not read." But: "Every field is an
  `Option`. A field the client did not ask for is not read from the
  database, and is not sent."
- Short sentences, common words. Prefer "send" to "emit", "use" to
  "utilise", "check" to "ascertain". One idea per sentence.
- Address the reader as "you". Use the present tense and the active voice.
- Define a word the first time it is used: *resource*, *mode*, *domain*,
  *layer*, *scope*, *loader*, *behaviour*. The glossary
  (`glossary.md`) has them all.
- Say *why* when zeste does something differently, in one or two
  sentences, without preaching.
- Avoid the old book's elliptical headings ("What goes out", "Its
  deletion rules"). Prefer descriptive ones: "Choosing which fields are
  sent", "How deletions follow foreign keys".
- Tables are good for reference, not for explanation. Do not explain a
  concept only through a table.

## Code

- Every example shown was really run. A command, an answer, a SQL
  statement comes from the sample (`sample/`), the tutorial's project
  (`book/tutorial-project/`) or a test; never write a result by hand.
- The tutorial quotes its project with mdbook's `{{#include …}}`: the
  files of `book/tutorial-project/steps/` and `library/`, and the
  outputs of `out/`, so that a replay changes the page. A list answer
  shortened by hand (`{…}`) is copied from `out/`. Run
  `book/tutorial-project/replay.sh` after a change of zeste, and read the
  pages whose outputs `git diff` shows.
- Every example must compile against the current code, or be marked as a
  fragment (`…`). Take examples from `sample/` whenever possible, and
  check them against the file (the attribute names, the function names).
- Never invent an attribute, a method or an option. When unsure, read the
  derive in `crates/zeste-macros` or the type in the other crates.
- Show HTTP exchanges as:

  ```text
  GET /trains?fields=id,name
  ```

  ```json
  {"nav": {…}, "results": [{"id": 1, "name": "Le Mistral"}]}
  ```

- Keep the comments in code short; explain in the text.

## Names and links

- Do not mention private projects or repositories (the application zeste
  was grown against, the plans repository). Say "a real Django
  application" when the example matters.
- Other chapters link to headings by their anchor (`inputs.md#hooks`).
  When a heading is renamed, keep its old anchor with mdbook's heading
  attribute: `## How a write can be checked {#hooks}`. Before renaming a
  heading, search the book for links to it: `grep -rn 'inputs.md#' book/src`.
- Check the book builds: `make book` (the API documentation first, which
  the links are checked against; then `mdbook build book`).

## Links to the API

The book links to zeste's API documentation, which `make book` builds and
publishes next to it, in `api/`. A link is written by the item's path, as
a user writes it in code; the `api-links` preprocessor
(`tools/book-links`) turns it into the page's URL and **fails the build**
when the path names nothing:

```text
error: src/queries/rows.md:12: `zeste::query::Quer` resolves to nothing in the API documentation
```

- The short form, the path shown as it is written:
  ``[`zeste::query::Query`]``.
- The explicit form, any text: ``[`Query`](api:zeste::query::Query)``.
- A member: ``[`select`](api:zeste::query::Query::select)`` (a method, a
  variant `zeste::query::Cond::And`, a field).
- A reference definition works too: `[query]: api:zeste::query::Query`.
- The paths go through zeste's re-exports (`zeste::query` is `zeste_query`,
  `zeste::prelude::Db`, `zeste::Application`); `zeste_auth::…` for
  zeste-auth.
- To find the path of an item, or check one:
  `cargo run -q -p book-links -- resolve zeste::query::Query::select`
  prints its page (after `make book`).
- Where two items share a path (the `Model` trait and its derive), say
  which, as rustdoc does: `derive@zeste::Model`, `trait@zeste::Model`. The
  link shows the path without it. `zeste::table_key!` is the macro.

What to link (not every name in backquotes: a page full of links reads
badly):

- each page's `## Reference` section, and the chapters' reference pages
  (`queries/reference.md`, `models/reference.md`), in full: every zeste
  item they list is linked, types, traits, derives, functions, methods
  (with their type: `zeste::query::Query::select`; a builder's
  `.body::<R>()` links `Audit::body`), associated constants, macros and
  modules, the text kept as the table writes it
  (``[`local(moment)`](api:zeste::django::time::local)``). Attributes
  (`#[row(from = …)]`) have no page: their derive is linked. Items of
  other crates re-exported by zeste (`jiff`, `serde_json::Value`)
  are not in the documentation and stay unlinked. Where a field and a
  method share a name, `field@` or `method@` says which;
- the first mention of a type on a page, where the text is about it
  (`Query`, `Db`, `Row`, `Cte`, `ApiError`…), not every passing mention;
- an item the text is about, where reading its API page is the next step.

Not in headings, nor in code blocks (they are left alone), nor the names
of Django or of other crates (`serde`, `jiff`): only zeste's crates are
documented.

`make book` builds the documentation, then the book; `make book-serve`
serves both. Run one of them after renaming an item: the build says which
links it broke.

## Diagrams

A diagram where a picture says what text says badly: an order of steps
(a request), what points to what (models, crates, joins), a shape (a
tree). Not to repeat a table or a list the page already has.

- **One or two per page**, near the text they illustrate, which still
  says everything: a reader may not see the image.
- **The source is in the page**, in [D2](https://d2lang.com), in a
  fenced block with a title. The title is the images' text for those who
  cannot see them, and the caption: say what the diagram shows, in a
  sentence.

  ````markdown
  ```d2 title="A list request through zeste: each step, and the error it can answer"
  client -> zeste: GET /stations
  ```
  ````

  `layout=elk` (or `dagre`) after the title changes the layout of one
  diagram; TALA is the default. `tools/book-d2` draws it when the book is
  built, once per theme, and again only when it changed; its README says
  more. A diagram D2 refuses fails the build, with the page and the line.
- **Generated when it shows the code's models.** The diagrams of the
  sample's and the tutorial's models are written by `zeste diagram`, in
  the replay scripts (`book/queries-project/run.sh`,
  `book/tutorial-project/replay.sh`), into `out/`, and included:

  ````markdown
  ```d2 title="The railway's models by domain"
  {{#include ../queries-project/out/sample-models.d2}}
  ```
  ````

  Never draw by hand what `zeste diagram` can draw: it would drift from
  the code.
- **Checked against the code**, as an example is: a diagram says what
  zeste does (the order of the steps, the names of the functions, the
  joins it writes), never what it might.
- Plain words in the boxes, few of them; no Markdown code spans (D2
  draws them badly). Names of code as they are written
  (`Region::subtree(2)`).
