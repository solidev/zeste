//! An mdbook preprocessor for diagrams: a fenced `d2` block of a page is
//! drawn by [D2](https://d2lang.com) when the book is built, once per
//! mdbook theme, and drawn again only when it changed. README.md says how
//! to use it.
//!
//! A page writes
//!
//! ````markdown
//! ```d2 title="A request, from the client to the database"
//! client -> server: GET /trains
//! ```
//! ````
//!
//! and gets a figure of one SVG per mdbook theme, each drawn with the D2
//! theme that fits it; the book's CSS shows the one of the theme the
//! reader chose, from the class mdbook sets on `<html>`. The title is the
//! images' `alt` and the figure's caption: a block without one fails the
//! build.
//!
//! Each SVG is kept in a cache, named by a hash of what D2 is given (the
//! source, the theme, the layout, the padding) and of the `d2` binary (its
//! path, size and date): a build that changed no diagram runs no `d2`. The
//! cache is published with the book through a link in `src/` (mdbook
//! empties its build folder at every build, `serve` included, and copies
//! what `src/` holds).

//!
//! The code: `main.rs` reads the book and writes it back; `settings.rs`
//! reads `book.toml` and finds `d2`; `pages.rs` turns the blocks into
//! figures; `render.rs` draws what the cache lacks.

mod pages;
mod render;
mod settings;

use std::collections::HashSet;
use std::fmt::Write as _;
use std::io::Read as _;
use std::path::PathBuf;
use std::process::ExitCode;

use serde_json::Value;

use pages::Pages;
use render::{prune, render};
use settings::{Settings, publish};

/// mdbook's themes, in the order of its menu, and the D2 theme each is
/// drawn with unless `book.toml` says another (`d2 themes` lists them).
const THEMES: [(&str, u64); 5] = [
    ("light", 0),
    ("rust", 105),
    ("coal", 200),
    ("navy", 200),
    ("ayu", 200),
];

/// The layouts D2 has bundled.
const LAYOUTS: [&str; 3] = ["dagre", "elk", "tala"];

/// Changed when what this preprocessor gives D2 changes in a way the hash
/// does not see.
const VERSION: &str = concat!("book-d2 ", env!("CARGO_PKG_VERSION"));

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    // `book-d2 supports <renderer>`: images are for the HTML renderer.
    if args.get(1).map(String::as_str) == Some("supports") {
        return if args.get(2).map(String::as_str) == Some("html") {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

/// The preprocessor: the book on stdin, the book with its figures on stdout.
fn run() -> Result<(), String> {
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|e| format!("book-d2: cannot read the book: {e}"))?;
    let input: Value =
        serde_json::from_str(&input).map_err(|e| format!("book-d2: not a book: {e}"))?;
    let (context, mut book) = match input {
        Value::Array(mut pair) if pair.len() == 2 => {
            let book = pair.pop().unwrap_or_default();
            (pair.pop().unwrap_or_default(), book)
        }
        _ => return Err("book-d2: expected [context, book] on stdin".into()),
    };
    let root = PathBuf::from(context["root"].as_str().unwrap_or("."));
    let config = &context["config"];
    let table = own_table(config);
    let src_name = config["book"]["src"].as_str().unwrap_or("src");
    let mut settings = Settings::read(&root, &table)?;
    settings.locate_d2(table["d2"].as_str().unwrap_or("d2"))?;
    std::fs::create_dir_all(&settings.cache)
        .map_err(|e| format!("book-d2: cannot make {}: {e}", settings.cache.display()))?;
    publish(&root.join(src_name), &settings.output_dir, &settings.cache)?;

    let mut pages = Pages::new(&settings, src_name);
    pages.walk(chapters(&mut book)?);
    let Pages {
        jobs, mut errors, ..
    } = pages;
    let used: HashSet<String> = jobs.keys().cloned().collect();
    errors.extend(render(&settings, jobs));
    if !errors.is_empty() {
        let mut message = String::new();
        for error in &errors {
            let _ = writeln!(message, "error: {error}");
        }
        let _ = write!(message, "book-d2: {} diagram(s) not drawn", errors.len());
        return Err(message);
    }
    prune(&settings.cache, &used);
    serde_json::to_writer(std::io::stdout(), &book)
        .map_err(|e| format!("book-d2: cannot write the book: {e}"))
}

/// The preprocessor's own table: `[preprocessor.d2]` by default, or the one
/// whose command runs `book-d2`.
fn own_table(config: &Value) -> Value {
    config["preprocessor"]
        .as_object()
        .and_then(|all| {
            all.iter()
                .find(|(name, _)| *name == "d2")
                .or_else(|| {
                    all.iter()
                        .find(|(_, v)| v["command"].as_str().is_some_and(|c| c.contains("book-d2")))
                })
                .map(|(_, v)| v.clone())
        })
        .unwrap_or_default()
}

/// The book's top-level items: `items` from mdbook 0.5, `sections` before
/// it (the two differ in nothing else this preprocessor reads). Neither is
/// an mdbook it does not know: an error, not a book left undrawn.
fn chapters(book: &mut Value) -> Result<&mut Value, String> {
    let key = if book.get("items").is_some() {
        "items"
    } else {
        "sections"
    };
    book.get_mut(key).ok_or_else(|| {
        "book-d2: the book has neither `items` (mdbook 0.5) nor `sections` (mdbook 0.4): \
         an mdbook this preprocessor does not know"
            .to_string()
    })
}

#[cfg(test)]
mod tests;
