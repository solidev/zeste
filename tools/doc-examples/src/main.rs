//! `doc-examples`: the examples of zeste's API documentation, held to the
//! code they are copied from (`make docs-check`, in `make lint`).
//!
//! rustdoc has no include of a part of a file, and a published crate reads
//! only its own folder, so an example is a copy, in the doc comment, of
//! lines of a project under `examples/`, which is built and tested. Its
//! first line says which, hidden by rustdoc:
//!
//! ````text
//! /// ```ignore
//! /// # // from: examples/hello/src/main.rs#main
//! /// fn main() -> std::process::ExitCode {
//! ///     zeste::cli::main(hello::app())
//! /// }
//! /// ```
//! ````
//!
//! In that file the lines are between `// ANCHOR: main` and
//! `// ANCHOR_END: main`, as those the book includes. A block made of
//! several pieces has a `from:` line before each.
//!
//! ```text
//! doc-examples            fail on a copy that is not its source's, on an
//!                         `ignore` block that names none (make docs-check)
//! doc-examples --write    write the copies again (make docs-write)
//! ```
//!
//! An `ignore` block is not compiled by `cargo test`: without a source
//! nothing would hold it, so it fails, unless `allow.txt` lists it with its
//! reason. A block that stands alone is a doctest instead, one that is no
//! code is `text`.
//!
//! The code: `blocks.rs` finds the fenced blocks of a file's doc comments;
//! `source.rs` reads an anchor's lines; `check.rs` compares and rewrites;
//! `allow.rs` reads the allow-list; `files.rs` lists the crates' files.

mod allow;
mod blocks;
mod check;
mod files;
mod source;

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let write = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => false,
        ["--write"] => true,
        _ => {
            eprintln!("usage: doc-examples [--write]");
            return ExitCode::FAILURE;
        }
    };
    match run(Path::new("."), write) {
        Ok(summary) => {
            println!("{summary}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

/// Checks (or writes) every file of the repository at `repo`; its summary,
/// or every problem in one error.
fn run(repo: &Path, write: bool) -> Result<String, String> {
    let allowed = allow::read(&repo.join(allow::FILE))?;
    let mut report = check::Report::default();
    for path in files::rust_files(repo)? {
        let file = repo.join(&path);
        let text = std::fs::read_to_string(&file).map_err(|e| format!("{path}: {e}"))?;
        let checked = check::file(&path, &text, repo, &allowed, &mut report);
        if write && checked != text {
            std::fs::write(&file, checked).map_err(|e| format!("{path}: {e}"))?;
            println!("{path}: written");
        }
    }
    report.finish(&allowed, write)
}

#[cfg(test)]
mod tests;
