//! The allow-list: what may stay over a ceiling, and why
//! (`tools/code-size/allow.txt`).
//!
//! One entry per line: the file, the function (none for the file itself),
//! the most lines it may have, and after ` # ` the reason, which is required:
//!
//! ```text
//! crates/zeste-query/src/lint/display.rs <Problem as Display>::fmt 86 # one match …
//! ```
//!
//! The thresholds are goals: code that reads best long (a `match` over many
//! cases, a template) stays long, said here. An entry holds one size: the
//! code cannot grow past it unnoticed.

use crate::limits::Over;

/// Where the allow-list is, from the workspace's root.
pub const FILE: &str = "tools/code-size/allow.txt";

/// One entry of the list.
#[derive(Debug, PartialEq, Eq)]
pub struct Allowed {
    /// Its line in the list, for a message.
    pub at: usize,
    /// The file.
    pub path: String,
    /// The function, as the report names it; `None` for the file.
    pub function: Option<String>,
    /// The most lines of code it may have.
    pub max: usize,
    /// Why it is longer than the ceiling.
    pub reason: String,
}

impl Allowed {
    /// The entry names this file or function.
    pub fn names(&self, over: &Over) -> bool {
        self.path == over.file.path
            && self.function.as_deref() == over.function.map(|g| g.name.as_str())
    }
}

/// The list at `path`; none when there is no such file.
pub fn read(path: &str) -> Result<Vec<Allowed>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => parse(&text).map_err(|e| format!("{path}:{e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("{path}: {e}")),
    }
}

/// The entries of a list's text; `Err("line: what is wrong")`.
pub fn parse(text: &str) -> Result<Vec<Allowed>, String> {
    let mut entries = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let at = i + 1;
        let wrong = |what: &str| format!("{at}: {what}: `path [function] max # reason`");
        let (entry, reason) = line.split_once(" # ").ok_or_else(|| wrong("no reason"))?;
        let words: Vec<&str> = entry.split_whitespace().collect();
        let [path, function @ .., max] = words.as_slice() else {
            return Err(wrong("no path or no size"));
        };
        let max = max.parse().map_err(|_| wrong("the size is not a number"))?;
        entries.push(Allowed {
            at,
            path: (*path).to_string(),
            function: (!function.is_empty()).then(|| function.join(" ")),
            max,
            reason: reason.trim().to_string(),
        });
    }
    Ok(entries)
}

#[cfg(test)]
mod tests;
