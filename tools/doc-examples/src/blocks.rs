//! The fenced blocks of a file's doc comments (`///`, `//!`).

/// What a `from:` line starts with, in a block: hidden by rustdoc.
const FROM: &str = "# // from: ";

/// A fenced block of a doc comment.
#[derive(Debug, PartialEq)]
pub struct Block {
    /// The index, in the file's lines, of its opening fence.
    pub open: usize,
    /// Of its closing fence.
    pub close: usize,
    /// What each of its lines starts with in the file, the comment's marker
    /// included: `    ///`.
    pub prefix: String,
    /// The spaces between the marker and the fence (a block in a list).
    pub indent: String,
    /// What follows the opening fence: `ignore`, `compile_fail`, nothing.
    pub info: String,
    /// Its lines, without the prefix and the indent.
    pub lines: Vec<String>,
}

impl Block {
    /// Whether rustdoc leaves it uncompiled though it is Rust: `ignore`, or
    /// `ignore-<target>`.
    pub fn is_ignored(&self) -> bool {
        self.info
            .split([',', ' '])
            .any(|word| word == "ignore" || word.starts_with("ignore-"))
    }

    /// The sources it names, in order: `examples/api/src/lib.rs#cors`.
    pub fn sources(&self) -> Vec<&str> {
        self.lines
            .iter()
            .filter_map(|line| line.strip_prefix(FROM))
            .map(str::trim)
            .collect()
    }

    /// Its first line shown, which names it in the allow-list.
    pub fn first_line(&self) -> &str {
        self.lines
            .iter()
            .map(|line| line.trim())
            .find(|line| !line.is_empty() && !line.starts_with("# "))
            .unwrap_or("")
    }

    /// `lines` as the file writes them.
    pub fn commented<'a>(
        &'a self,
        lines: impl IntoIterator<Item = &'a String> + 'a,
    ) -> impl Iterator<Item = String> + 'a {
        lines.into_iter().map(|line| {
            if line.is_empty() {
                self.prefix.clone()
            } else {
                format!("{} {}{line}", self.prefix, self.indent)
            }
        })
    }
}

/// The `from:` line of a source.
pub fn from_line(source: &str) -> String {
    format!("{FROM}{source}")
}

/// The blocks of a file's lines, in order. A fence never closed is left to
/// rustdoc, which warns of it.
pub fn blocks(lines: &[&str]) -> Vec<Block> {
    let mut out = Vec::new();
    let mut current: Option<(String, Block)> = None;
    for (index, line) in lines.iter().enumerate() {
        let Some((prefix, text)) = comment(line) else {
            // The end of the comment, so of its block.
            current = None;
            continue;
        };
        match current.take() {
            None => current = opening(prefix, text, index),
            Some((fence, mut block)) => {
                if text.trim() == fence {
                    block.close = index;
                    out.push(block);
                } else {
                    let line = text.strip_prefix(block.indent.as_str());
                    block
                        .lines
                        .push(line.unwrap_or(text.trim_start()).to_owned());
                    current = Some((fence, block));
                }
            }
        }
    }
    out
}

/// A doc comment's line: its prefix, and its text without the space that
/// follows the marker.
fn comment(line: &str) -> Option<(&str, &str)> {
    let start = line.len() - line.trim_start().len();
    let rest = &line[start..];
    if !(rest.starts_with("///") || rest.starts_with("//!")) || rest.starts_with("////") {
        return None;
    }
    let (prefix, text) = line.split_at(start + 3);
    Some((prefix, text.strip_prefix(' ').unwrap_or(text)))
}

/// The block a line opens, with its fence.
fn opening(prefix: &str, text: &str, index: usize) -> Option<(String, Block)> {
    let trimmed = text.trim_start();
    let ticks = trimmed.len() - trimmed.trim_start_matches('`').len();
    // Three backquotes at least; none in what follows: else it is a span.
    if ticks < 3 || trimmed[ticks..].contains('`') {
        return None;
    }
    let block = Block {
        open: index,
        close: index,
        prefix: prefix.to_owned(),
        indent: text[..text.len() - trimmed.len()].to_owned(),
        info: trimmed[ticks..].trim().to_owned(),
        lines: Vec::new(),
    };
    Some((trimmed[..ticks].to_owned(), block))
}
