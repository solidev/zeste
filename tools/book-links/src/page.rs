//! A chapter: its links to the API rewritten, outside code blocks and
//! inline code, each one checked against the [`Index`].

use std::fmt::Write as _;
use std::path::PathBuf;

use crate::index::Index;

/// A chapter being rewritten, and what its links need.
pub(crate) struct Page<'a> {
    /// The table the links are checked against.
    pub(crate) index: &'a Index,
    /// Where the links point (`api/`, or a URL with `{crate}`).
    pub(crate) base: &'a str,
    /// How many directories down the chapter is: `queries/rows.md` is 1.
    pub(crate) depth: usize,
    /// The chapter's file, to say on which line a broken link is.
    pub(crate) source: PathBuf,
    /// The chapter's name in the errors: `src/queries/rows.md`.
    pub(crate) name: String,
}

impl Page<'_> {
    /// The chapter's text, its links rewritten; fenced blocks left as they are.
    pub(crate) fn rewrite(&self, content: &str, errors: &mut Vec<String>) -> String {
        let mut out = String::with_capacity(content.len());
        let mut fence: Option<(char, usize)> = None;
        for line in content.split_inclusive('\n') {
            let trimmed = line.trim_start();
            let run = |c: char| trimmed.chars().take_while(|&x| x == c).count();
            match fence {
                Some((c, n)) => {
                    if run(c) >= n && trimmed.trim_start_matches(c).trim().is_empty() {
                        fence = None;
                    }
                    out.push_str(line);
                    continue;
                }
                None => {
                    for c in ['`', '~'] {
                        if run(c) >= 3 {
                            fence = Some((c, run(c)));
                        }
                    }
                    if fence.is_some() {
                        out.push_str(line);
                        continue;
                    }
                }
            }
            out.push_str(&self.line(line, errors));
        }
        out
    }

    /// One line outside a fenced block: reference definitions, `[…](api:…)`
    /// and ``[`path`]`` links rewritten, inline code left alone.
    fn line(&self, line: &str, errors: &mut Vec<String>) -> String {
        // A reference definition: `[query]: api:zeste::query::Query`.
        let trimmed = line.trim_start();
        if trimmed.starts_with('[')
            && let Some((label, target)) = trimmed.split_once("]: api:")
        {
            let path = target.trim();
            if !label.contains(']') && !path.contains(' ') {
                let indent = &line[..line.len() - trimmed.len()];
                let url = self.url(path, &format!("api:{path}"), errors);
                let end = if line.ends_with('\n') { "\n" } else { "" };
                return format!("{indent}{label}]: {url}{end}");
            }
        }
        let mut out = String::with_capacity(line.len());
        let mut i = 0;
        while i < line.len() {
            let rest = &line[i..];
            // An explicit link: `[text](api:path)`.
            if let Some(after) = rest.strip_prefix("](api:")
                && let Some(end) = after.find(')')
            {
                let path = &after[..end];
                let url = self.url(path, &format!("api:{path}"), errors);
                let _ = write!(out, "]({url} \"{}\")", display(path));
                i += "](api:".len() + end + 1;
                continue;
            }
            // The short form: [`zeste::query::Query`].
            if let Some(after) = rest.strip_prefix("[`")
                && let Some(end) = after.find("`]")
            {
                let path = &after[..end];
                let next = after[end + 2..].chars().next();
                if !matches!(next, Some('(' | '[' | ':')) && self.is_path(path) {
                    let url = self.url(path, &format!("[`{path}`]"), errors);
                    let _ = write!(out, "[`{}`]({url} \"{}\")", display(path), display(path));
                    i += 2 + end + 2;
                    continue;
                }
            }
            // Inline code is left alone: `` `](api:…)` ``.
            if rest.starts_with('`') {
                let n = rest.chars().take_while(|&c| c == '`').count();
                let ticks = &rest[..n];
                if let Some(end) = rest[n..].find(ticks) {
                    out.push_str(&rest[..n + end + n]);
                    i += n + end + n;
                    continue;
                }
                out.push_str(ticks);
                i += n;
                continue;
            }
            let c = rest.chars().next().unwrap_or(' ');
            out.push(c);
            i += c.len_utf8();
        }
        out
    }

    /// `zeste::query::Query`, `derive@zeste::Row`, `zeste::table_key!`: a path
    /// into a documented crate.
    fn is_path(&self, text: &str) -> bool {
        let path = text.split_once('@').map_or(text, |(_, p)| p);
        let path = path.trim_end_matches('!').trim_end_matches("()");
        let mut segments = path.split("::");
        let first = segments.next().unwrap_or("");
        let ident = |s: &str| {
            !s.is_empty()
                && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                && !s.starts_with(|c: char| c.is_ascii_digit())
        };
        ident(first) && self.index.is_crate(first) && path.split("::").all(ident)
    }

    /// The link's URL; a broken one is recorded, and left as written.
    pub(crate) fn url(&self, path: &str, written: &str, errors: &mut Vec<String>) -> String {
        match self.index.resolve(path) {
            Ok((file, anchor)) => {
                let mut url = if self.base.contains("://") {
                    let krate = file.split('/').next().unwrap_or("").replace('_', "-");
                    format!("{}{file}", self.base.replace("{crate}", &krate))
                } else {
                    format!("{}{}{file}", "../".repeat(self.depth), self.base)
                };
                if let Some(anchor) = anchor {
                    url.push('#');
                    url.push_str(&anchor);
                }
                url
            }
            Err(error) => {
                let line = std::fs::read_to_string(&self.source)
                    .ok()
                    .and_then(|s| {
                        let needle = format!("{written})");
                        s.lines()
                            .position(|l| l.contains(&needle))
                            .or_else(|| s.lines().position(|l| l.contains(written)))
                    })
                    .map(|n| format!(":{}", n + 1))
                    .unwrap_or_default();
                errors.push(format!("{}{line}: {error}", self.name));
                written.to_string()
            }
        }
    }
}

/// What a link shows: the path without its `kind@`.
fn display(path: &str) -> &str {
    path.split_once('@').map_or(path, |(_, p)| p)
}
