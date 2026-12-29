//! A file's blocks compared with their sources, and written again.

use std::path::Path;

use crate::allow::{self, Allowed};
use crate::blocks::{Block, blocks, from_line};
use crate::source;

/// What was found over the files.
#[derive(Default)]
pub struct Report {
    /// The blocks that name a source.
    copies: usize,
    /// The copies that were not their source's.
    drifted: Vec<String>,
    /// What `--write` cannot mend: a source that is not there, a block that
    /// names none.
    problems: Vec<String>,
    /// The entries of the allow-list met.
    allowed: Vec<usize>,
}

/// Checks the blocks of the file at `path`; its text with each copy written
/// from its source.
pub fn file(
    path: &str,
    text: &str,
    repo: &Path,
    allowed: &[Allowed],
    report: &mut Report,
) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<String> = Vec::new();
    let mut next = 0;
    for block in blocks(&lines) {
        let place = format!("{path}:{}", block.open + 1);
        let Some(wanted) = report.wanted(&block, path, &place, repo, allowed) else {
            continue;
        };
        if wanted != block.lines {
            report.drifted.push(difference(&place, &block, &wanted));
        }
        out.extend(lines[next..=block.open].iter().map(|l| l.to_string()));
        out.extend(block.commented(&wanted));
        next = block.close;
    }
    out.extend(lines[next..].iter().map(|l| l.to_string()));
    let mut written = out.join("\n");
    if text.ends_with('\n') {
        written.push('\n');
    }
    written
}

impl Report {
    /// The lines a block must have; `None` for a block that is not a copy,
    /// or whose source is not found.
    fn wanted(
        &mut self,
        block: &Block,
        path: &str,
        place: &str,
        repo: &Path,
        allowed: &[Allowed],
    ) -> Option<Vec<String>> {
        let sources = block.sources();
        if sources.is_empty() {
            if block.is_ignored() {
                self.unsourced(block, path, place, allowed);
            }
            return None;
        }
        self.copies += 1;
        let mut wanted = Vec::new();
        for source in sources {
            match source::lines(source, repo) {
                Ok(lines) => {
                    if !wanted.is_empty() {
                        wanted.push(String::new());
                    }
                    wanted.push(from_line(source));
                    wanted.extend(lines);
                }
                Err(problem) => {
                    self.problems.push(format!("{place}: {problem}"));
                    return None;
                }
            }
        }
        Some(wanted)
    }

    /// An `ignore` block without a source: in the allow-list, or a problem.
    fn unsourced(&mut self, block: &Block, path: &str, place: &str, allowed: &[Allowed]) {
        let entry = allowed
            .iter()
            .position(|a| a.path == path && a.first_line == block.first_line());
        match entry {
            Some(entry) => self.allowed.push(entry),
            None => self.problems.push(format!(
                "{place}: an `ignore` block is not compiled, and this one names no source: \
                 start it with `# // from: examples/…#anchor`, or make it a doctest"
            )),
        }
    }

    /// The summary, or every problem in one error. After `--write`, a copy
    /// that had drifted is mended.
    pub fn finish(mut self, allowed: &[Allowed], written: bool) -> Result<String, String> {
        for (index, entry) in allowed.iter().enumerate() {
            if !self.allowed.contains(&index) {
                self.problems.push(format!(
                    "{}: no `ignore` block of {} starts with `{}`: remove the entry",
                    allow::FILE,
                    entry.path,
                    entry.first_line
                ));
            }
        }
        let drifted = self.drifted.len();
        if !written {
            self.problems.append(&mut self.drifted);
        }
        if self.problems.is_empty() {
            return Ok(format!(
                "doc-examples: {} copies{}, {} allowed without a source",
                self.copies,
                if written {
                    format!(" ({drifted} written)")
                } else {
                    String::new()
                },
                self.allowed.len()
            ));
        }
        let mut message = String::new();
        for problem in &self.problems {
            message.push_str(&format!("error: {problem}\n"));
        }
        message.push_str(&format!("doc-examples: {} problem(s)", self.problems.len()));
        Err(message)
    }
}

/// The first line that differs, said.
fn difference(place: &str, block: &Block, wanted: &[String]) -> String {
    let at = block
        .lines
        .iter()
        .zip(wanted)
        .position(|(have, want)| have != want)
        .unwrap_or(block.lines.len().min(wanted.len()));
    let shown = |line: Option<&String>| match line {
        Some(line) => format!("`{}`", line.trim()),
        None => "nothing more".to_owned(),
    };
    format!(
        "{place}: the copy is not its source's (`make docs-write` copies it again): line {} \
         has {}, the source {}",
        block.open + 2 + at,
        shown(block.lines.get(at)),
        shown(wanted.get(at)),
    )
}
