//! The book's mdbook preprocessor: links to zeste's API documentation,
//! written by the path a user writes, checked when the book is built.
//!
//! A chapter writes
//!
//! ```markdown
//! [`Query`](api:zeste::query::Query), [`select`](api:zeste::query::Query::select)
//! [`zeste::query::Query`]
//! ```
//!
//! and gets a link to the item's page in the API documentation, relative
//! to the chapter (`../api/zeste_query/query/struct.Query.html`). A path
//! that resolves to nothing, or to two items, fails the build with the
//! page and the path.
//!
//! The table of items is read from rustdoc's own HTML (stable output):
//! each crate's `all.html` (every item and its page), its modules'
//! `index.html` (the modules, and their `pub use … as …` re-exports, so
//! `zeste::query` is `zeste_query`), and an item's page for its members'
//! anchors (`#method.select`).
//!
//! Settings, in `book.toml`:
//!
//! ```toml
//! [preprocessor.api-links]
//! command = "cargo run -q -p book-links --"
//! docs = "../target/book-api/doc"   # the documentation checked against
//! base = "api/"                     # where the links point
//! ```
//!
//! `base` is relative to the book's root (`api/` is the copy `make book`
//! publishes next to the book), or a URL where `{crate}` stands for the
//! crate's name: `https://docs.rs/{crate}/0.0.1/`.
//!
//! `cargo run -q -p book-links -- resolve zeste::query::Query::select`,
//! from the repository's root, says where a path leads (`BOOK_API_DOCS`
//! for another documentation than `target/book-api/doc`).

//!
//! The code: `main.rs` reads the book and walks its chapters; `index.rs`
//! reads rustdoc's HTML into a table of items (`index/resolve.rs`: a path
//! to its page); `page.rs` rewrites a chapter's links.

mod index;
mod page;

use std::fmt::Write as _;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::Value;

use index::Index;
use page::Page;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    // `book-links supports <renderer>`: every renderer, the links are plain URLs.
    if args.get(1).map(String::as_str) == Some("supports") {
        return ExitCode::SUCCESS;
    }
    // `book-links resolve <path>…`, from the repository's root: where each
    // path leads, to find the one to write.
    if args.get(1).map(String::as_str) == Some("resolve") {
        return resolve(&args[2..]);
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

/// The preprocessor: the book on stdin, the book with its links on stdout.
fn run() -> Result<(), String> {
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|e| format!("book-links: cannot read the book: {e}"))?;
    let input: Value =
        serde_json::from_str(&input).map_err(|e| format!("book-links: not a book: {e}"))?;
    let (context, mut book) = match input {
        Value::Array(mut pair) if pair.len() == 2 => {
            let book = pair.pop().unwrap_or_default();
            (pair.pop().unwrap_or_default(), book)
        }
        _ => return Err("book-links: expected [context, book] on stdin".into()),
    };
    let root = PathBuf::from(context["root"].as_str().unwrap_or("."));
    let config = &context["config"];
    let settings = &config["preprocessor"]["api-links"];
    let docs = root.join(
        settings["docs"]
            .as_str()
            .unwrap_or("../target/book-api/doc"),
    );
    let docs = docs.canonicalize().unwrap_or(docs);
    let base = settings["base"].as_str().unwrap_or("api/").to_string();
    let src_name = config["book"]["src"].as_str().unwrap_or("src");
    let src = root.join(src_name);

    let index = Index::load(&docs)?;
    let mut errors = Vec::new();
    walk(
        chapters(&mut book)?,
        &index,
        &base,
        (&src, src_name),
        &mut errors,
    );
    if !errors.is_empty() {
        let mut message = String::new();
        for error in &errors {
            let _ = writeln!(message, "error: {error}");
        }
        let _ = write!(
            message,
            "book-links: {} link(s) to the API documentation do not resolve (checked against {})",
            errors.len(),
            docs.display()
        );
        return Err(message);
    }
    serde_json::to_writer(std::io::stdout(), &book)
        .map_err(|e| format!("book-links: cannot write the book: {e}"))
}

/// `book-links resolve <path>…`: where each path leads, or why it does not.
fn resolve(paths: &[String]) -> ExitCode {
    let docs = std::env::var("BOOK_API_DOCS").unwrap_or_else(|_| "target/book-api/doc".into());
    let index = match Index::load(Path::new(&docs)) {
        Ok(index) => index,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    let mut status = ExitCode::SUCCESS;
    for path in paths {
        match index.resolve(path) {
            Ok((file, anchor)) => {
                let anchor = anchor.map(|a| format!("#{a}")).unwrap_or_default();
                println!("{path}\t{file}{anchor}");
            }
            Err(error) => {
                println!("{path}\terror: {error}");
                status = ExitCode::FAILURE;
            }
        }
    }
    status
}

/// The book's top-level items: `items` from mdbook 0.5, `sections` before
/// it. Neither is an mdbook this preprocessor does not know: an error, not
/// a book left as it was, whose links would be left unchecked.
fn chapters(book: &mut Value) -> Result<&mut Value, String> {
    let key = if book.get("items").is_some() {
        "items"
    } else {
        "sections"
    };
    book.get_mut(key).ok_or_else(|| {
        "book-links: the book has neither `items` (mdbook 0.5) nor `sections` (mdbook 0.4): \
         an mdbook this preprocessor does not know"
            .to_string()
    })
}

/// Every chapter of the book, its sub-chapters included.
fn walk(
    items: &mut Value,
    index: &Index,
    base: &str,
    src: (&Path, &str),
    errors: &mut Vec<String>,
) {
    let Some(items) = items.as_array_mut() else {
        return;
    };
    for item in items {
        let Some(chapter) = item.get_mut("Chapter") else {
            continue;
        };
        if let (Some(content), Some(path)) = (chapter["content"].as_str(), chapter["path"].as_str())
        {
            let source = chapter["source_path"].as_str().unwrap_or(path).to_string();
            let page = Page {
                index,
                base,
                depth: Path::new(path).components().count().saturating_sub(1),
                source: src.0.join(&source),
                name: format!("{}/{source}", src.1),
            };
            let content = page.rewrite(content, errors);
            chapter["content"] = Value::String(content);
        }
        walk(&mut chapter["sub_items"], index, base, src, errors);
    }
}

#[cfg(test)]
mod tests;
