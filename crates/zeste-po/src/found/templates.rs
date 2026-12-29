//! The messages of a crate's templates: each `tr!(..)` in its
//! `templates/` folder, the folders its `askama.toml` names and the
//! templates beside its Rust ([`super::template_files`]; askama
//! passes a Rust macro of an expression through as it is), with a `{#
//! Translators: … #}` comment on the line above.

use std::path::{Path, PathBuf};
use std::str::FromStr;

use proc_macro2::TokenStream;

use super::rust::{self as scan, Found, Source};

/// The template folders of the crate in `dir`.
pub fn folders(dir: &Path) -> Vec<PathBuf> {
    let mut folders = vec![dir.join("templates")];
    let askama = std::fs::read_to_string(dir.join("askama.toml")).unwrap_or_default();
    if let Some(dirs) = crate::found::section_value(&askama, "[general]", "dirs") {
        folders.extend(crate::found::strings(&dirs).iter().map(|d| dir.join(d)));
    }
    folders.sort();
    folders.dedup();
    folders.retain(|f| f.is_dir());
    folders
}

/// The messages of a template's text; `file` is how the places name it.
pub fn template(text: &str, file: &str) -> Vec<Found> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..].find("tr!(").map(|at| from + at) {
        from = at + 4;
        let glued = text[..at]
            .chars()
            .last()
            .is_some_and(|c| c.is_alphanumeric() || c == '_');
        let Some(end) = closing(&text[at + 3..]).map(|end| at + 3 + end) else {
            continue;
        };
        let Ok(tokens) = TokenStream::from_str(&text[at..=end]) else {
            continue;
        };
        if glued {
            continue;
        }
        let line = text[..at].matches('\n').count();
        scan::walk(tokens, &Source { text, file, line }, &mut found);
        from = end + 1;
    }
    found
}

/// The place of the `)` that closes the `(` `text` starts with, strings
/// (`"…"`, `r#"…"#`) skipped.
fn closing(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let (mut depth, mut at) = (0usize, 0usize);
    while at < bytes.len() {
        match bytes[at] {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(at);
                }
            }
            b'"' => at = string_end(text, at)?,
            b'r' if matches!(bytes.get(at + 1), Some(b'#' | b'"')) => at = raw_end(text, at)?,
            _ => {}
        }
        at += 1;
    }
    None
}

/// The place of the `"` that ends the string opened at `start`.
fn string_end(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut at = start + 1;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 1,
            b'"' => return Some(at),
            _ => {}
        }
        at += 1;
    }
    None
}

/// The place of the last `#` (or `"`) that ends the raw string at `start`.
fn raw_end(text: &str, start: usize) -> Option<usize> {
    let hashes = text[start + 1..].bytes().take_while(|b| *b == b'#').count();
    let open = start + 1 + hashes;
    if text.as_bytes().get(open) != Some(&b'"') {
        return Some(start);
    }
    let close = format!("\"{}", "#".repeat(hashes));
    text[open + 1..]
        .find(&close)
        .map(|at| open + at + close.len())
}
