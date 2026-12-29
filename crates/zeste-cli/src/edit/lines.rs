//! Lines of a crate's `lib.rs` placed by their neighbours, not by `syn`:
//! a model's `mod` and its re-export, written by `zeste add model` and by
//! `inspect`.

use super::Refused;

/// A model's module and its re-export in a models crate's `lib.rs`:
/// `mod book;` after the last module (or below the crate's doc, for the
/// first), `pub use book::*;` after the last re-export (or after the
/// modules). Nothing changes for a line that is there.
pub fn module_insert(source: &str, module: &str) -> Result<String, Refused> {
    let line = format!("mod {module};");
    let source = after_last(source, "mod ", &line)
        .or_else(|| below_doc(source, &line))
        .ok_or("it has no module and no `//!` doc to put one below")?;
    let line = format!("pub use {module}::*;");
    after_last(&source, "pub use ", &line)
        .or_else(|| after_last(&source, "mod ", &line))
        .ok_or_else(|| "it has no module to put the re-export after".to_owned())
}

/// `line` after the last line that starts with `prefix`; `None` when no
/// line does. Nothing changes when `line` is there already.
pub fn after_last(source: &str, prefix: &str, line: &str) -> Option<String> {
    if source.lines().any(|l| l.trim() == line) {
        return Some(source.to_owned());
    }
    let mut at = None;
    let mut offset = 0;
    for text in source.split_inclusive('\n') {
        offset += text.len();
        if text.starts_with(prefix) {
            at = Some(offset);
        }
    }
    let mut out = source.to_owned();
    out.insert_str(at?, &format!("{line}\n"));
    Some(out)
}

/// `line` below the crate's doc (its `//!` lines), after a blank line;
/// `None` when the file does not start with one.
pub fn below_doc(source: &str, line: &str) -> Option<String> {
    let at: usize = source
        .split_inclusive('\n')
        .take_while(|text| text.starts_with("//!"))
        .map(str::len)
        .sum();
    if at == 0 {
        return None;
    }
    let mut out = source.to_owned();
    out.insert_str(at, &format!("\n{line}\n"));
    Some(out)
}
