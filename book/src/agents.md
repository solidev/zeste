# Using zeste with coding agents

A coding agent (Claude Code, Codex, Cursor, Copilot…) writes Rust well, but
it has not read zeste: zeste is young, and its names still change. Left
alone, an agent writes what it knows instead: a Django habit, an axum
handler, an sqlx query, a migration by hand. zeste gives it three files,
published with this book and written for an agent that builds an
**application** with zeste:

<!-- The link to AGENTS.md is written AGENTS%2Emd: mdbook turns every
link to a .md file, HTML's included, into one to its page, AGENTS.html,
which does not exist. Makefile's `book` copies the files next to the book. -->

| File | What it is | How an agent uses it |
| --- | --- | --- |
| <a href="AGENTS%2Emd" download="AGENTS.md">AGENTS.md</a> | the rules and the canonical code of a zeste application, in 400 lines at most: the commands, the layout, a model, a query, a resource, its rules, a hook, an action, a test, the mistakes to avoid, and where each topic is in the book | read whole, at the start of every session |
| <a href="llms.txt">llms.txt</a> | the book's pages, by part, each with its first sentence ([llmstxt.org](https://llmstxt.org/)) | an index, to find a page |
| <a href="llms-full.txt">llms-full.txt</a> | every page of this book in one file | searched, or read in part |

## Setting it up

Copy `AGENTS.md` into your application's repository, at its root. Codex,
Cursor, Copilot, Gemini CLI and most other agents read a file of that
name at the start of a session; for Claude Code, add a `CLAUDE.md` whose
only line is `@AGENTS.md`. If your project has an `AGENTS.md` already,
add the file next to it under another name (`ZESTE.md`) and a line to
yours that says to read it.

The file points the agent to the zeste it builds with: a clone of zeste's
repository, at the tag of the version your `Cargo.toml` names, beside your
application:

```bash
git clone --depth 1 --branch v0.0.1 https://github.com/solidev/zeste ../zeste
```

It holds this book (`book/src/`), the [tutorial's
project](tutorial/index.md) (`book/tutorial-project/library/`), the
examples (`examples/`) and the [sample](sample.md) (`sample/`): what the
agent reads there is what it compiles against, not what another zeste
does.

When you update zeste, check the new tag out and copy `AGENTS.md` again:
it is the clone's `book/agents/AGENTS.md`.

## What the agent is asked to do

The file asks of the agent what [the contract](contract.md) asks of you:
`cargo build`, `zeste check` and `cargo test` with a database, and to read
the sentence of a compile error ([Compile errors](errors.md)) before it
changes the code. Most of what an agent gets wrong in a zeste application
is then a compile error or a failed check, at the line, which it can fix
by itself.

## How the files are kept current

- `llms.txt` and `llms-full.txt` are written from this book's pages each
  time the book is built, its examples included: they say what the book
  says.
- `AGENTS.md` is written by hand, and checked when the book is built and
  by `make lint`: each of its snippets names the file of zeste's
  repository it is copied from (`// from: …`), and must still be found
  there, line for line; each page and file it names must exist; and it
  must stay under 400 lines.

These are for writing applications. Working on zeste itself is another
matter, in [Working on zeste](contributing.md).
