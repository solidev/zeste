//! `code-size`: zeste's lines of code per file and per function (`make size`),
//! and the check `make lint` runs on them (`--check`).
//!
//! Walks `crates/`, `tools/`, `sample/` and `examples/` from the workspace's
//! root, measures every Rust file with a parser (`measure.rs`), sorts it into a kind (library
//! code, unit tests, integration tests; frozen compile-error modules and
//! generated migrations skipped: `files.rs`), and holds it to the thresholds
//! of `limits.rs`:
//!
//! - a library file: 250 lines of code (target), 500 (ceiling);
//! - a function: 50 (target), 80 (ceiling; 150 for one that writes a single
//!   `quote!` block);
//! - a test file: 600 (target), 1,000 (ceiling); a test function: 150 (target,
//!   no ceiling: a test reads as one scenario).
//!
//! A line of code holds a token; comments, doc comments and blank lines do not
//! count, nor the lines of `#[cfg(test)]` items, counted as tests.
//!
//! ```text
//! code-size [--undoc] [--tsv] [CRATE…]   report (make size)
//! code-size --check                      fail over a ceiling (make lint)
//! ```
//!
//! The report (`report.rs`) lists, per crate, what is over a target or a
//! ceiling; `CRATE` limits it to those crates (`zeste-db`, `book-d2`; `sample`
//! or `examples` for all of their crates); `--undoc` lists the `pub` items without a doc;
//! `--tsv` prints every measure, a line per file and per function, for a
//! script. The check (`check.rs`) fails on what is over a ceiling and not
//! in the allow-list, `tools/code-size/allow.txt` (`allow.rs`), and on an
//! entry of that list that is no longer needed.

mod allow;
mod check;
mod files;
mod limits;
mod measure;
mod report;

use std::process::ExitCode;

/// The command line.
pub struct Options {
    /// List the `pub` items without a doc.
    pub undoc: bool,
    /// Print every measure, tab-separated.
    pub tsv: bool,
    /// Check the ceilings, for `make lint`.
    pub check: bool,
    /// The crates to report on; all when empty.
    pub crates: Vec<String>,
}

fn main() -> ExitCode {
    let options = match options() {
        Ok(Some(options)) => options,
        Ok(None) => return ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("code-size: {message}");
            return ExitCode::FAILURE;
        }
    };
    let files = match files::measure_all(&options.crates) {
        Ok(files) => files,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    let allowed = match allow::read(allow::FILE) {
        Ok(allowed) => allowed,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    if options.check {
        return check::run(&files, &allowed);
    }
    if options.tsv {
        report::tsv(&files);
    } else {
        report::print(&files, &options, &allowed);
    }
    ExitCode::SUCCESS
}

/// The command line read; `None` when it asked for the help.
fn options() -> Result<Option<Options>, String> {
    let mut options = Options {
        undoc: false,
        tsv: false,
        check: false,
        crates: vec![],
    };
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--undoc" => options.undoc = true,
            "--tsv" => options.tsv = true,
            "--check" => options.check = true,
            "-h" | "--help" => {
                println!("code-size [--undoc] [--tsv] [CRATE…]\ncode-size --check");
                return Ok(None);
            }
            a if a.starts_with('-') => return Err(format!("unknown option {a}")),
            a => options.crates.push(a.to_string()),
        }
    }
    if options.check && (!options.crates.is_empty() || options.tsv || options.undoc) {
        return Err("--check checks the whole workspace, alone".into());
    }
    Ok(Some(options))
}
