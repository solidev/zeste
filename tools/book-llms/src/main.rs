//! The book's mdbook preprocessor for coding agents: the files an agent
//! that writes an application with zeste reads, kept current by the build.
//!
//! - `llms.txt`: the book's pages, by part, each with its first sentence
//!   ([llmstxt.org](https://llmstxt.org/)).
//! - `llms-full.txt`: every page of the book in one file, its includes
//!   expanded and its links made relative to the book's root.
//! - `AGENTS.md` (`book/agents/AGENTS.md`, written by hand) is checked:
//!   each snippet that says `// from: <path>` is still in that file, line
//!   for line and in order, each path of the repository it names exists,
//!   and it stays short ([`agents::MAX_LINES`]).
//!
//! The book is not changed: the files are written to `out`, which
//! `make book` copies next to the book (mdbook empties its output at each
//! build, and copies no `.md` file of `src` but its pages).
//!
//! Settings, in `book.toml`:
//!
//! ```toml
//! [preprocessor.llms]
//! command = "cargo run -q -p book-llms --"
//! after = ["links", "api-links"]   # includes expanded, API links resolved
//! out = "../target/book-llms"      # where the files are written
//! agents = "agents/AGENTS.md"      # the file checked
//! repository = ".."                # the root its paths are read from
//! exclude = ["contributing.md"]    # pages for zeste's own contributors
//! ```
//!
//! `cargo run -q -p book-llms -- check`, from the repository's root, checks
//! `AGENTS.md` alone, without mdbook (`make lint`).
//!
//! The code: `agents.rs` checks AGENTS.md; `pages.rs` reads the book's
//! pages and writes the two files; `links.rs` makes a page's links
//! relative to the book's root.

mod agents;
mod links;
mod pages;

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::Value;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let result = match args.get(1).map(String::as_str) {
        // `book-llms supports <renderer>`: the html one only (book.toml).
        Some("supports") => return ExitCode::SUCCESS,
        Some("check") => agents::check(Path::new("book/agents/AGENTS.md"), Path::new(".")),
        _ => run(),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

/// The preprocessor: the book on stdin, the same book on stdout, the files
/// written to `out`.
fn run() -> Result<(), String> {
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|e| format!("book-llms: cannot read the book: {e}"))?;
    let input: Value =
        serde_json::from_str(&input).map_err(|e| format!("book-llms: not a book: {e}"))?;
    let [context, book] = <[Value; 2]>::try_from(input.as_array().cloned().unwrap_or_default())
        .map_err(|_| "book-llms: expected [context, book] on stdin".to_string())?;
    let root = PathBuf::from(context["root"].as_str().unwrap_or("."));
    let config = &context["config"];
    let settings = &config["preprocessor"]["llms"];
    let setting = |key: &str, default: &str| root.join(settings[key].as_str().unwrap_or(default));
    let exclude: Vec<&str> = settings["exclude"]
        .as_array()
        .map(|names| names.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();

    agents::check(
        &setting("agents", "agents/AGENTS.md"),
        &setting("repository", ".."),
    )?;

    let book_info = pages::Info {
        title: config["book"]["title"].as_str().unwrap_or("zeste"),
        description: config["book"]["description"].as_str().unwrap_or(""),
        version: env!("CARGO_PKG_VERSION"),
    };
    let items = pages::read(&book, &exclude)?;
    let out = setting("out", "../target/book-llms");
    std::fs::create_dir_all(&out)
        .map_err(|e| format!("book-llms: cannot create {}: {e}", out.display()))?;
    write(&out.join("llms.txt"), &pages::index(&book_info, &items))?;
    write(&out.join("llms-full.txt"), &pages::full(&book_info, &items))?;

    serde_json::to_writer(std::io::stdout(), &book)
        .map_err(|e| format!("book-llms: cannot write the book: {e}"))
}

/// Writes `text` to `path`, unless it is already there: an unchanged file
/// keeps its date.
fn write(path: &Path, text: &str) -> Result<(), String> {
    if std::fs::read_to_string(path).is_ok_and(|old| old == text) {
        return Ok(());
    }
    std::fs::write(path, text)
        .map_err(|e| format!("book-llms: cannot write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests;
