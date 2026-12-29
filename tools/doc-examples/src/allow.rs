//! The `ignore` blocks that may name no source: `allow.txt`, one a line,
//! each with its reason.

use std::path::Path;

/// The allow-list, from the repository's root.
pub const FILE: &str = "tools/doc-examples/allow.txt";

/// A block allowed.
#[derive(Debug, PartialEq)]
pub struct Allowed {
    /// Its file, from the repository's root.
    pub path: String,
    /// Its first line shown.
    pub first_line: String,
}

/// The list; an entry without a reason is an error.
pub fn read(file: &Path) -> Result<Vec<Allowed>, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{FILE}: {e}"))?;
    parse(&text)
}

/// `<path> <the block's first line> # <reason>`: the last ` # ` starts the
/// reason; a line starting with `#` is a comment.
pub fn parse(text: &str) -> Result<Vec<Allowed>, String> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty() && !line.starts_with('#'))
        .map(|(index, line)| {
            entry(line).ok_or_else(|| {
                format!(
                    "{FILE}:{}: write `<path> <the block's first line> # <reason>`",
                    index + 1
                )
            })
        })
        .collect()
}

fn entry(line: &str) -> Option<Allowed> {
    let (block, reason) = line.rsplit_once(" # ")?;
    let (path, first_line) = block.trim().split_once(' ')?;
    (!reason.trim().is_empty()).then(|| Allowed {
        path: path.to_owned(),
        first_line: first_line.trim().to_owned(),
    })
}
