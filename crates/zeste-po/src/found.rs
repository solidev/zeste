//! The messages a crate's code uses: each `tr!(..)`, `#[msg(..)]` and
//! `#[choice(..)]` of its Rust files, read as tokens (a call inside
//! another macro is found), and each `tr!(..)` of its templates (in
//! `templates/`, and beside the Rust under `src/`). What
//! `zeste messages` gathers into the catalogues, and what a library's
//! `catalogue!()` holds its list of texts (`locale/<crate>.pot`) to.

use std::path::{Path, PathBuf};

mod pot;
pub mod rust;
mod template_files;
pub mod templates;

pub use pot::pot;
pub use rust::Found;
pub use template_files::template_files;

/// The messages of the crate in `dir`: the Rust files of `sources`
/// (folders or files), then its templates, each in its files' order.
pub fn messages(dir: &Path, sources: &[PathBuf]) -> Vec<Found> {
    let mut code: Vec<PathBuf> = Vec::new();
    for source in sources {
        match source.is_dir() {
            true => code.extend(files(source, Some("rs"))),
            false if source.is_file() => code.push(source.clone()),
            false => {}
        }
    }
    code.sort();
    code.dedup();
    let mut found = Vec::new();
    for file in code {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        found.extend(rust::rust(&text, &relative(dir, &file)));
    }
    for file in template_files(dir) {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        found.extend(templates::template(&text, &relative(dir, &file)));
    }
    found
}

/// A crate's usual targets' sources: `src/`, `tests/`, `examples/`,
/// `benches/`, `build.rs` (those it has): what a library's list of texts
/// is made of.
pub fn usual_sources(dir: &Path) -> Vec<PathBuf> {
    ["src", "tests", "examples", "benches", "build.rs"]
        .iter()
        .map(|name| dir.join(name))
        .filter(|path| path.exists())
        .collect()
}

/// The files under `dir` (with the extension `ext`), sorted.
pub fn files(dir: &Path, ext: Option<&str>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(files(&path, ext));
        } else if ext.is_none_or(|ext| path.extension().is_some_and(|e| e == ext)) {
            out.push(path);
        }
    }
    out.sort();
    out
}

/// `path` from `dir`, with `/`.
fn relative(dir: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(dir).unwrap_or(path);
    relative.to_string_lossy().replace('\\', "/")
}

/// The text after `key =` in the table `section` of a TOML file, an
/// array read to its closing bracket across lines.
pub fn section_value(text: &str, section: &str, key: &str) -> Option<String> {
    let mut inside = false;
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let line = line.split(" #").next().unwrap_or("").trim();
        if line.starts_with('[') && !line.contains('=') {
            inside = line == section;
            continue;
        }
        let Some((name, rest)) = line.split_once('=') else {
            continue;
        };
        if !inside || name.trim() != key {
            continue;
        }
        let mut value = rest.trim().to_owned();
        if value.starts_with('[') {
            while !value.contains(']') {
                let Some(next) = lines.next() else { break };
                value.push(' ');
                value.push_str(next.split(" #").next().unwrap_or("").trim());
            }
        }
        return Some(value);
    }
    None
}

/// The quoted strings of a value (`["fr", "en"]`), in order.
pub fn strings(value: &str) -> Vec<String> {
    value
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}
