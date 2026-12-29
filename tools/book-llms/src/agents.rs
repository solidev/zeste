//! `AGENTS.md`, checked: written by hand, it must not drift from zeste.
//!
//! - A fenced block whose first line is `// from: <path>` (or `# from:`)
//!   quotes that file of the repository: each of its other lines, trimmed,
//!   is a line of the file, in the file's order. Lines may be left out
//!   (`// …` says so), none may be added or changed. When the code
//!   changes, the snippet fails here and is copied again.
//! - Each path of the repository it names (`book/src/…`, `sample/…`,
//!   `book/tutorial-project/…`) exists, and so does each page of the book
//!   it names alone, in backquotes (`` `cli.md` `` is `book/src/cli.md`).
//! - It stays under [`MAX_LINES`]: it is read whole, at every session.

use std::path::Path;

/// The most lines `AGENTS.md` may have.
pub const MAX_LINES: usize = 400;

/// What a path of the repository starts with, in the text.
const ROOTS: [&str; 3] = ["book/src/", "book/tutorial-project/", "sample/"];

/// Checks the file against the repository at `repo`; every problem in one
/// error.
pub fn check(file: &Path, repo: &Path) -> Result<(), String> {
    let text = std::fs::read_to_string(file)
        .map_err(|e| format!("book-llms: cannot read {}: {e}", file.display()))?;
    let mut problems = Vec::new();
    let lines = text.lines().count();
    if lines > MAX_LINES {
        problems.push(format!(
            "{lines} lines, over {MAX_LINES}: keep it short, link to the book"
        ));
    }
    for block in blocks(&text) {
        if let Err(problem) = quoted(&block, repo) {
            problems.push(problem);
        }
    }
    for path in paths(&text) {
        if !repo.join(&path).exists() {
            problems.push(format!("`{path}` is not a path of the repository"));
        }
    }
    if problems.is_empty() {
        return Ok(());
    }
    let mut message = String::new();
    for problem in &problems {
        message.push_str(&format!("error: {}: {problem}\n", file.display()));
    }
    message.push_str(&format!(
        "book-llms: {} problem(s) in {}",
        problems.len(),
        file.display()
    ));
    Err(message)
}

/// A fenced block that quotes a file: the file, and the block's lines.
#[derive(Debug, PartialEq)]
pub struct Block {
    pub source: String,
    /// The block's line in the file, from 1.
    pub line: usize,
    pub lines: Vec<String>,
}

/// The fenced blocks whose first line is `// from: <path>`.
pub fn blocks(text: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut current: Option<Block> = None;
    // Outside a block, at its first line, or further in.
    let mut fenced = false;
    let mut first = false;
    for (number, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            fenced = !fenced;
            first = fenced;
            out.extend(current.take());
            continue;
        }
        if first {
            // Only the first line says what the block quotes.
            first = false;
            current = trimmed
                .strip_prefix("// from: ")
                .or_else(|| trimmed.strip_prefix("# from: "))
                .map(|source| Block {
                    source: source.trim().to_string(),
                    line: number + 1,
                    lines: Vec::new(),
                });
        } else if let Some(block) = current.as_mut() {
            block.lines.push(trimmed.to_string());
        }
    }
    out
}

/// The block's lines are lines of its file, in order.
pub fn quoted(block: &Block, repo: &Path) -> Result<(), String> {
    let path = repo.join(&block.source);
    let source = std::fs::read_to_string(&path).map_err(|e| {
        format!(
            "the block of line {} quotes `{}`: {e}",
            block.line, block.source
        )
    })?;
    let mut lines = source.lines().map(str::trim);
    for wanted in &block.lines {
        if wanted.is_empty() || wanted == "// …" || wanted == "…" {
            continue;
        }
        if !lines.any(|line| line == wanted) {
            return Err(format!(
                "the block of line {} quotes `{}`, which has no line `{wanted}` after the ones before it: copy it again",
                block.line, block.source
            ));
        }
    }
    Ok(())
}

/// The paths of the repository the text names.
pub fn paths(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for root in ROOTS {
        let mut rest = text;
        while let Some(start) = rest.find(root) {
            let after_boundary = start == 0
                || !rest[..start]
                    .chars()
                    .last()
                    .is_some_and(|c| c.is_alphanumeric() || c == '/' || c == '-' || c == '_');
            let path: String = rest[start..]
                .chars()
                .take_while(|c| c.is_alphanumeric() || "/._-".contains(*c))
                .collect();
            let path = path.trim_end_matches(['.', '/']).to_string();
            if after_boundary && !path.contains('*') && !out.contains(&path) {
                out.push(path);
            }
            rest = &rest[start + root.len()..];
        }
    }
    for page in text
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|span| is_page(span))
    {
        let path = format!("book/src/{page}");
        if !out.contains(&path) {
            out.push(path);
        }
    }
    out
}

/// A page of the book named alone: `cli.md`, `queries/index.md`; not
/// `AGENTS.md`, which is no page.
fn is_page(span: &str) -> bool {
    span.strip_suffix(".md").is_some_and(|stem| {
        !stem.is_empty()
            && !stem.starts_with("book/")
            && stem
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "/-_".contains(c))
    })
}
