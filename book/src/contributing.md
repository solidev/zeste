# Working on zeste

This page is for those who change zeste itself. It says how zeste keeps
its promise ([What zeste checks, and when](contract.md)) in its own code:
no panic on a request, and compile errors written for a person.

## Before a commit

```bash
make lint      # formatting, clippy on three feature sets, the documentation, the sample's check, the code's size, the examples
make test      # every test, on the PostgreSQL of docker-compose.yml (make db)
make ci        # both, and the book: what the CI runs
```

`make test-nodb` runs the tests that need no server, with
`ZESTE_TEST_SKIP_DATABASE=1`; without it, a test that needs PostgreSQL and
does not find it fails. `make test-e2e` builds projects with `zeste new`
and `zeste inspect`, and is run by hand.

The sample's tests are written with zeste's own tools
([Testing an application](testing.md)): a `#[zeste::test]` in a
transaction rolled back, a schema of its own where a test needs commits,
concurrency or a pool, the client for the API. A test of zeste's that
checks a web framework (CORS, a route of its own, the adapters) goes
through the framework's router: `api_axum.rs` and `api_actix.rs` run the
same cases as `api_zeste.rs`, which goes through zeste's dispatch. The
shared schemas are named `zeste_test_…` in the test database, and kept
from one run to the next.

The book has three projects of its own, whose outputs its pages include:
`book/tutorial-project/replay.sh`, `book/site-project/replay.sh` and
`book/queries-project/run.sh`. Run
them after a change that the book shows, and read the pages whose files
`git diff` lists.

`make book` builds the API documentation of zeste's crates, then the book,
whose links to it are written by path (``[`zeste::query::Query`]``) and
checked: renaming an item fails the build at each page that names it.
`make book-serve` serves both. `book/STYLE.md` says how the book is
written.

The book is built by [mdBook](https://rust-lang.github.io/mdBook/) 0.5
(0.5.4, the version the CI installs: `MDBOOK_VERSION` in
`.gitlab-ci.yml`), with three preprocessors of zeste's own,
`tools/book-links`, `tools/book-d2` and `tools/book-llms`, which `make
book` runs with `cargo run`. Install it
with [cargo-binstall](https://github.com/cargo-bins/cargo-binstall), which
downloads its released binary, or build it:

```bash
cargo binstall mdbook            # or: cargo install mdbook
```

The book's diagrams are written in [D2](https://d2lang.com), in the
pages, and drawn when the book is built (`tools/book-d2`): `make book`,
`make book-serve` and so `make ci` need the `d2` binary, version 0.9 or
later, on `PATH` (`D2=/path/to/d2` for another). `make d2-check` says
whether it is there, and how to install it:

```bash
curl -fsSL https://d2lang.com/install.sh | sh -s --
```

or take the binary from its release
(`d2-v0.9.0-linux-amd64.tar.gz` on
[GitHub](https://github.com/terrastruct/d2/releases), `bin/d2` in it), as
the CI does (`D2_VERSION`). Its layouts, TALA included, are in the binary.

A diagram is drawn again only when it changed: the drawings are kept in
`target/book-d2`.

The files for coding agents ([Using zeste with coding agents](agents.md))
are an application writer's, not a contributor's: `llms.txt` and
`llms-full.txt` are written from the book by `tools/book-llms` as it is
built; `book/agents/AGENTS.md` is written by hand, and `make lint` (`make
agents-check`) and `make book` check it. A change of the code that one of
its snippets quotes (`// from: …`) fails there: copy the snippet again,
and keep the file under its 400 lines. A change of what an application
writes (a derive's keys, a command, the layout) is said there too.

## What goes in the core {#core}

zeste's core is what the database and the API need, typed and checked:
the queries (`zeste-query`), the database (`zeste-db`), the API
(`zeste-api`: resources, views, inputs, filters, pagination, rules,
throttling, OpenAPI, the plugin API, the web adapters), the derives
(`zeste-macros`), the application's command line and testing
(`zeste-core`). **Every other feature is a plugin crate**, `zeste-<name>`,
on `zeste-core`, re-exported by the facade `zeste` behind its feature, as
jobs, mail, events, embeddings, files, images, the cache, the pages, the
audit log, metrics, the API's documentation, diagrams and Django's
formats are ([A plugin in its own crate](plugin-crate.md)).

A feature that needs what the plugin API cannot give adds **the
extension point** to the core (a method of `Setup`, a trait), and the
feature to its crate: so the next plugin, zeste's or someone else's, has
it too. `Setup::on_test` (a plugin's state in a test) and
`zeste::storage::Copies` (a storage serving another plugin's files) came
that way. `crates/zeste-plugin-example`, built and tested with the rest,
fails when the public API stops being enough for a plugin outside.

## The code's shape

zeste is written in small files and short functions, so that a reader
finds a piece by its name and reads it in one screen.

- **A file holds one concern.** A module is `foo.rs`, its children in
  `foo/` (no `mod.rs`); a type's methods may live in several children, by
  concern (`app.rs`, `app/problems.rs`). New modules are private and the
  parent re-exports what is public: moving code never changes a path a
  user writes.
- **A function says what it does in a few named steps.** A long one is cut
  into helpers named for their step, or into a short-lived struct when the
  steps share many locals (`Reading`, `Writing`).
- **Every file starts with a `//!`** saying what it holds and who calls
  it; a parent's says where its children are. Every `pub` item has a doc,
  and each library crate has `#![warn(missing_docs)]`. A comment says why.
- **Unit tests are in `foo/tests.rs`** (`#[cfg(test)] mod tests;` at the
  end of `foo.rs`). An integration test file over about 600 lines becomes
  modules of the same binary, by subject: `tests/foo.rs` keeps the models
  and helpers and declares `#[path = "foo/bar.rs"] mod bar;`, each child
  starting with `use super::*;`. Never a new file directly in `tests/`:
  each one is a binary of its own, linked again at every build. Paths a
  test reads relative to its file (`seed = "../../seed.sql"`) and its
  snapshots (`foo/snapshots/`) follow it.
- **A derive parses, then checks, then emits**: `model.rs` holds the parsed
  `ModelDef`, `model/args.rs` and `model/field.rs` read the attributes,
  the checks come before any code is written, in the order their errors
  are reported, and `model/emit/*.rs` writes each generated item in a
  function of its own.
- **Templates are files**: the text the `zeste` tool writes is in
  `crates/zeste-cli/templates/`, read by `include_str!`, filled by
  `format!` with named arguments (a blank without its argument does not
  compile).

**The sizes.** A line of code holds a token: comments, docs and blank
lines do not count, nor `#[cfg(test)]` items.

| | Target | Ceiling (`make lint` fails over it) |
| --- | ---: | ---: |
| A file | 250 | 500 |
| A function | 50 | 80; 150 when it ends with one `quote!` and has at most 20 lines besides |
| A test file (`tests/`, `foo/tests.rs`) | 600 | 1,000 |
| A test function | 150 | none: a test reads as one scenario, and its file's ceiling bounds it |

The thresholds are goals, not obligations: cut where the code reads
better, stop where it would read worse. Code that reads best long (a
`match` with one short arm per case, a template) stays long, with an
entry in `tools/code-size/allow.txt`: its file, its function, the most
lines it may have and the reason, one line:

```text
crates/zeste-query/src/lint/display.rs <Problem as Display>::fmt 86 # one match over every problem, …
```

An entry that is no longer needed fails the check too. `make size` lists
what is over a target, crate by crate (`CRATE=zeste-db`, `ARGS=--undoc`
for the `pub` items without a doc); `make size-check` is the check `make
lint` runs. The frozen compile-error modules (`*_checks.rs`) and the
generated migrations are not measured.

## An example in the API documentation {#doc-examples}

An example that does not compile teaches a mistake. Each code block of a
doc comment is held to something:

- **It stands alone**: a doctest, plain ```` ``` ````, its setup hidden by
  `# `. A crate that `zeste` depends on names itself
  (`# use zeste_api::…`).
- **It needs an application** (a derive with its model, an action, a
  plugin's line): a copy of lines of a project under `examples/`, which
  `make test` builds and tests. The block is `ignore`, and its first line,
  which rustdoc hides, says where it comes from:

  ````rust
  /// ```ignore
  /// # // from: examples/api/src/trains/views.rs#resource
  /// ```
  ````

- **It is not code** (a tree, a command's output): `text`.
- **It must not compile**: `compile_fail` ([below](#writing-a-compile-error)).

To add a copy: put the lines between `// ANCHOR: name` and
`// ANCHOR_END: name` in the example that suits them, write the block
with its `from:` line alone, and run `make docs-write`, which fills it.
A block made of several pieces has a `from:` line before each. The
example stays an application someone could have written: what suits none
of the five is better a doctest.

`make docs-check` (in `make lint`) fails on a copy that is no longer its
source's lines, and on an `ignore` block without a source. After a change
of an example, `make docs-write` writes the copies again: read `git diff`,
since the sentences around a block may name what changed. A block that
neither way can hold goes to `tools/doc-examples/allow.txt` with its
reason; there is none today.

## No panic in the run-time crates

A panic reached by a request is a `500` ([A panic is an
answer](contract.md#a-panic-is-an-answer)), but zeste's own code must not
cause one. The five crates that run on a request or a job (`zeste-query`,
`zeste-db`, `zeste-api`, `zeste-auth`, `zeste-core`) deny the lints that write a
panic, outside their tests:

```rust
// crates/zeste-query/src/lib.rs
{{#include ../../crates/zeste-query/src/lib.rs:13:25}}
```

So a new `unwrap`, `expect`, `panic!` or `unreachable!` does not pass
`make lint`. Return an error instead, or rewrite the code so that nothing
can fail. When a panic cannot happen and an error would be noise, allow
the lint on the function, with its reason, in one line:

```rust
// crates/zeste-db/src/postgres/types.rs
{{#include ../../crates/zeste-db/src/postgres/types.rs:57:62}}
```

The reason is what a reviewer reads: why this cannot happen, or why a
panic is right here (a test, a command a developer runs, a mistake of an
application's start that `zeste check` shows at once).

`indexing_slicing` and arithmetic are not denied: almost every index is
bounded by the line above it. An index or a size that comes from outside
(a body, a URL, a value read from the database) is bounded where it is
read.

## Writing a compile error

A mistake the derives can see is refused when the code compiles, with a
sentence of zeste's at the attribute that is wrong. Each such error is
designed, and tested by its text.

1. **Write the check in the derive**, with `syn::Error::new_spanned`, or
   as a bound whose `#[diagnostic::on_unimplemented]` says the sentence.
   A message is a sentence for a person: what is wrong, and what to
   write instead.
2. **Add a `compile_fail` block** to the module of its kind,
   `crates/zeste-core/src/*_checks.rs`, with a comment that holds the sentence:

   ````rust
   // crates/zeste-core/src/choices_checks.rs
   //! ```compile_fail
   //! # use zeste::prelude::*;
   //! # …
   //! let booked = Query::<Reservation>::new().filter(Reservation::status().eq("bookd"));
   //! // error: column cannot be compared with `&str`
   //! ```
   ````

   A block that needs a feature of zeste says it in a comment,
   `// features: nested-routes` (hidden with `#` if it must): the blocks
   of each set of features are built with those features on, the others
   without them, so a block can also show what a feature's absence
   refuses (`nested_checks.rs`). The doctest of such a block is written
   on an item of the same `cfg` (`#[cfg(feature = "nested-routes")] pub
   mod with_the_feature {}`), so that `cargo test` runs it only where it
   means something.
3. **Run `cargo test -p zeste --test errors`.** It builds every block and
   holds it to its comments, both ways: each `// error:` text must be in
   one of the block's errors, and each error must hold one of the texts.
   A block without a comment fails, and so does an error that comes
   besides the one meant.
4. **Add the sentence to [Compile errors](errors.md)**, with what to do.

If the sentence cannot be made clear, the check goes to `zeste check`
instead: a mistake found at check time is found in time too.

## A new message to clients {#messages}

A sentence zeste says to a client is a variant of
[`Msg`](api:zeste::api::Msg) (`crates/zeste-api/src/messages/msg.rs`, its
English in `#[msg("…")]`), never a literal. A new one needs four things:

1. the variant, and its code in `Msg::code` when it has one of DRF's;
2. its French in `crates/zeste-api/locale/fr.po`, DRF's or Django's own
   French when the English is theirs;
3. zeste-api's list of its texts updated: `ZESTE_BLESS=1 cargo test -p
   zeste-api` rewrites `locale/zeste-api.pot` (zeste-api does not build with
   a text missing from it, and its `cargo test` fails while the list is
   not the code's);
4. its line in `crates/zeste/tests/messages.rs` (a variant without one
   does not compile), and the frozen table accepted
   (`crates/zeste/tests/snapshots/messages__messages.snap`).

zeste-auth's sentences are its `AuthMsg`, with their own `locale/`.

## Typing without weight

A check that moves a mistake to compile time is judged by what it costs
the person who writes the code, before what it catches: zeste aims to be
as easy to write as Django. Diesel shows where full typing leads (types
that change with every call, errors that fill a screen, long builds),
and these rules keep zeste away from it:

1. A query's type never depends on its filters, joins or order:
   [`Query<M>`](api:zeste::query::Query) stays `Query<M>` in a loop or behind an `if`. Only
   `select` changes it.
2. At most two type parameters on a type an application sees, with
   defaults, and never a type one must name to write an ordinary
   function.
3. Concrete types the derives generate, or a marker with a default that
   they set (`Path<T, N = NotNull>`), rather than a computation in the
   type system that a developer must write.
4. A check in a derive rather than in a trait bound: the derive says
   what is wrong in words, at the attribute.
5. Every new compile error is designed and frozen (above). If its
   message cannot be made clear, the check goes to `zeste check`.
6. `zeste check` is a legitimate place for a check: it is part of what a
   developer runs ([What zeste checks, and when](contract.md)).
7. The escape hatches stay easy, and their names say what they are
   (`raw`, `unchecked`, `query_sql`).
8. A change of zeste's types does not make an edit of an application
   longer to rebuild: measure the sample and a large application, with
   and without, best of three.

## A release

zeste's crates have one version and are published together: it is written
in the workspace's `Cargo.toml`, in `[workspace.package]` and beside each
crate of `[workspace.dependencies]` (`version = "=0.0.2"`: a crate asks for
the others exactly at its own). After changing it, `git grep -F 0.0.2` says
where the old one is still written (the book, the READMEs), the book's
projects are replayed, the [release notes](release-notes.md) say what the
release brings and what an application has to change, and `CHANGELOG.md`
lists its commits with their text.

```bash
tools/publish.sh             # the order and the versions checked, every crate built from its archive
tools/publish.sh --publish   # the uploads, one crate after the other
```

The first uploads nothing, and must have passed on the same commit for the
second to start. It stops at a refusal of crates.io's, and goes on from
there when it is run again.

A project on the checkout, to try a change of zeste in an application:
`zeste new library --zeste PATH`, the tool installed by `make install-cli`.
