//! A crate's template files: those of its template folders (`templates/`,
//! `askama.toml`'s `dirs`), and those beside its Rust under `src/`
//! (`#[zeste::template("list.html")]`), known by their extension.

use std::path::{Path, PathBuf};

use super::templates::folders;

/// The extensions of templates beside the Rust: askama's usual ones.
const USUAL: [&str; 7] = ["html", "htm", "xml", "txt", "j2", "jinja", "jinja2"];

/// The template files of the crate in `dir`, sorted, each once.
pub fn template_files(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = folders(dir)
        .iter()
        .flat_map(|folder| super::files(folder, None))
        .collect();
    let extensions = extensions(dir);
    out.extend(
        super::files(&dir.join("src"), None)
            .into_iter()
            .filter(|file| has_extension(file, &extensions)),
    );
    out.sort();
    out.dedup();
    out
}

/// The usual extensions and those `askama.toml`'s escapers add.
fn extensions(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = USUAL.iter().map(|e| (*e).to_owned()).collect();
    let askama = std::fs::read_to_string(dir.join("askama.toml")).unwrap_or_default();
    for escaper in askama.split("[[escaper]]").skip(1) {
        let table = format!("[[escaper]]\n{escaper}");
        if let Some(value) = super::section_value(&table, "[[escaper]]", "extensions") {
            out.extend(super::strings(&value));
        }
    }
    out
}

/// Whether `file`'s extension is one of `extensions`.
fn has_extension(file: &Path, extensions: &[String]) -> bool {
    file.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| extensions.iter().any(|x| x == e))
}
