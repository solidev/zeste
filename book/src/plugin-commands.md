# Commands and tools of your own

zeste has **two command lines**, and a crate of yours can add to each:

| | The application's | The `zeste` tool's |
| --- | --- | --- |
| Run as | `zeste migrate`, `zeste check`, `zeste diagram`… (the tool runs `cargo run -p <app> -- migrate`) | `zeste new`, `zeste add model`, `zeste inspect`, `zeste doctor` |
| Needs | the application compiled: its models, resources, pages | the project's files only: it writes and edits them |
| Django's | a management command (`manage.py migrate`) | `django-admin startproject`, `startapp` |
| A crate adds one by | a plugin's `setup.command(..)` | a program `zeste-xyz` on the `PATH` |

## A command of the application's line

A plugin's command is what [`Setup::command`](plugins.md#reference)
gives (the [example plugin](plugin-crate.md#its-command) has
`visits-prune`): once the application installs the plugin (`.with(..)`),
`zeste visits-prune` runs it, and `zeste help` lists it under "the
plugins'".

A **development tool** should not need an application to install it,
nor be in the application's production build for it. zeste's facade has
the answer for zeste's own crates: `zeste::cli::main(app)`, what an
application's `main` calls, adds the commands of the plugin crates whose
**features** are on:

```rust
// crates/zeste/src/lib.rs (the facade)
pub fn main(app: crate::Application) -> std::process::ExitCode {
    zeste_core::cli::main(with_commands(app))
}

/// `app` with the commands of the plugin crates whose features are on.
pub fn with_commands(app: crate::Application) -> crate::Application {
    #[cfg(feature = "diagram")]
    let app = app.with(zeste_diagram::Command);
    app
}
```

`zeste diagram` is the crate `zeste-diagram`'s: the feature `diagram` (on
by default) brings the crate and its command, a plugin that adds nothing
but it:

```rust
// crates/zeste-diagram/src/command.rs
pub struct Command;

impl Plugin for Command {
    fn install(self, setup: &mut Setup<'_>) {
        setup.command("diagram", ABOUT, |input| async move { run(input) });
    }
}
```

`run` reads its arguments (`input.args`), draws, prints. A plugin crate
outside zeste's workspace gives such a command the same way, a plugin of
one command, that the application adds in its `main` only, the place
that runs the command line:

```rust
// src/main.rs of an application
fn main() -> std::process::ExitCode {
    zeste::cli::main(app::app().with(my_tool::Command))
}
```

The application's `app()`, which the server and the tests build, does
not have it.

## A command of the `zeste` tool: `zeste-xyz` on the `PATH`

The tool runs, as cargo does, a program of another crate:

- `zeste xyz …` that the tool does not know runs **`zeste-xyz …`** when
  one is on the `PATH`, and the application's own command (`cargo run
  -p <app> -- xyz …`) when there is none;
- `zeste add kind …` that it does not know (it knows `domain`, `layer`,
  `model`, `resource`) runs **`zeste-add-kind …`**.

The program gets the arguments after the command's name, and the
project's root in **`ZESTE_PROJECT`** (when the tool runs in one). Its
exit code is the tool's.

`zeste add pages` is such a program: `zeste-add-pages`, of the crate
`zeste-pages-cli` (`cargo install zeste-pages-cli`). Without it:

```text
error: zeste add pages: not a kind the tool knows (domain, layer, model, resource), and no
`zeste-add-pages` on the PATH: install the crate that gives it (`zeste add pages` is
`cargo install zeste-pages-cli`)
```

### Writing one, with `zeste-cli` as a library

A tool that writes a project should write it as `zeste add` does: find
the project and its domains, refuse to overwrite a file, edit a Rust file
by its syntax tree, say what it edited. `zeste-cli` is a library for
that. `zeste-add-pages` is the example; its `main` reads its arguments
with clap and calls its function:

```rust
// crates/zeste-pages-cli/src/main.rs
{{#include ../../crates/zeste-pages-cli/src/main.rs:main}}
```

What it takes of `zeste-cli`:

```rust
// crates/zeste-pages-cli/src/add.rs
{{#include ../../crates/zeste-pages-cli/src/add.rs:uses}}
```

| Of `zeste-cli` | What for |
| --- | --- |
| `project::Project::find()` | the project of the current folder: its root, its application, where its domains are (`project.layer_dir("catalog", "pages")`) |
| `names` | the names of crates and modules as the tool writes them (`krate`, `ident`, `snake`, `plural`), and their checks (`check_domain`, `check_model`) |
| `add::write_new(path, text)` | a new file; an error when it exists (the tool never overwrites) |
| `add::edit_rust(file, what, edit)` | a Rust file edited, or the line to add said when the edit cannot be made |
| `edit` | the edits themselves: a `mod`, a call in a chain (`.set::<…>()` in `pages()`), a derive, a dependency in a manifest |
| `add::resource::model_fields`, `models_home` | a model's fields and the domain whose models crate has it |
| `RuleArg`, `Result` | `--rule`'s values, the tool's result |

Its work, the page set's files written and mounted:

```rust
{{#include ../../crates/zeste-pages-cli/src/add.rs:pages}}
```

```rust
{{#include ../../crates/zeste-pages-cli/src/add.rs:mount}}
```

### Its crate

```toml
[package]
name = "zeste-pages-cli"

[[bin]]
name = "zeste-add-pages"
path = "src/main.rs"

[dependencies]
zeste-cli = "0.0.2"
clap = { version = "4", features = ["derive"] }
```

A program named `zeste-<command>` (or `zeste-add-<kind>`), installed by
`cargo install`: the tool finds it on the `PATH`. Its templates are in
the crate (`include_str!`), its tests beside them: those of
`zeste-add-pages` check what it writes of a model's fields
(`src/templates/tests.rs`), and the book's tutorial runs it end to end
([A library site](site/index.md)).

## Which one?

- It needs the application's models, resources or database: a
  **command of the application's line**, given by a plugin.
- It writes the project's files, before the application compiles (a
  new crate, a module, templates): a **tool command**, `zeste-xyz`.
