//! `code-size --check`, for `make lint`: fails on a file or a function over
//! its ceiling that the allow-list does not name, or names with fewer lines,
//! and on an entry of the list no longer needed (under its ceiling, or gone).
//! The messages are `path:line: …`, the form editors read.

use std::process::ExitCode;

use crate::allow::{self, Allowed};
use crate::files::File;
use crate::limits::{self, Over};

/// Checks `files` against the ceilings and the `allowed` list.
pub fn run(files: &[File], allowed: &[Allowed]) -> ExitCode {
    let files: Vec<&File> = files.iter().collect();
    let over: Vec<Over> = limits::overs(&files)
        .into_iter()
        .filter(Over::over_ceiling)
        .collect();
    let mut failures = 0;
    for o in &over {
        if let Some(message) = refused(o, allowed) {
            println!("{message}");
            failures += 1;
        }
    }
    for entry in allowed {
        if !over.iter().any(|o| entry.names(o)) {
            println!(
                "{}:{}: `{}{}` is not over its ceiling (or not found): remove the entry",
                allow::FILE,
                entry.at,
                entry.path,
                entry
                    .function
                    .as_ref()
                    .map_or(String::new(), |f| format!(" {f}"))
            );
            failures += 1;
        }
    }
    if failures > 0 {
        println!(
            "code-size: {failures} problem(s): split or cut what is over a ceiling \
             (book/src/contributing.md, \"The code's shape\"), or name it in {} with \
             its size and the reason it reads best long",
            allow::FILE
        );
        return ExitCode::FAILURE;
    }
    println!(
        "code-size: no file or function over its ceiling ({} allowed in {})",
        allowed.len(),
        allow::FILE
    );
    ExitCode::SUCCESS
}

/// What is wrong with one file or function over its ceiling; `None` when
/// the allow-list lets it be.
fn refused(o: &Over, allowed: &[Allowed]) -> Option<String> {
    let at = format!("{}:{}: {}", o.file.path, o.line(), o.what());
    let ceiling = o.limit.ceiling.unwrap_or_default();
    match allowed.iter().find(|a| a.names(o)) {
        Some(a) if o.lines <= a.max => None,
        Some(a) => Some(format!(
            "{at} is {} {}, over the {} that {}:{} allows",
            o.lines,
            o.unit(),
            a.max,
            allow::FILE,
            a.at
        )),
        None => Some(format!(
            "{at} is {} {} (ceiling {ceiling})",
            o.lines,
            o.unit()
        )),
    }
}
