//! The table of items: what rustdoc documented, read from its HTML.
//!
//! [`Index::load`] reads each crate's `all.html` (every item and its page)
//! and its modules' `index.html` (the modules, and their `pub use … as …`
//! re-exports, kept as aliases: `zeste::query` is `zeste_query`);
//! [`Index::lookup`] finds the items a path names, aliases followed.
//! Resolving what a chapter writes (a kind, a member) is in `resolve.rs`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

mod resolve;

/// What rustdoc documented: every item's path, and the page it is on.
pub(crate) struct Index {
    /// The documentation's root folder.
    pub(crate) docs: PathBuf,
    /// `zeste_query::query::Query` → its page(s), `struct.Query.html`.
    pub(crate) items: HashMap<String, Vec<Item>>,
    /// A module re-exported under another name: `zeste::query` → `zeste_query`.
    pub(crate) aliases: HashMap<String, String>,
}

/// One documented item: its page, and what it is.
#[derive(Clone, Debug)]
pub(crate) struct Item {
    /// The page, relative to the documentation's root.
    file: String,
    /// rustdoc's word for it: `struct`, `trait`, `derive`, `fn`, `mod`…
    kind: String,
}

impl Index {
    /// Reads the documentation under `docs`: every crate's items and modules.
    pub(crate) fn load(docs: &Path) -> Result<Self, String> {
        let mut index = Index {
            docs: docs.to_path_buf(),
            items: HashMap::new(),
            aliases: HashMap::new(),
        };
        let crates = std::fs::read_dir(docs).map_err(|e| {
            format!(
                "book-links: no API documentation at {} ({e}): `make book` builds it before the book",
                docs.display()
            )
        })?;
        for entry in crates.flatten() {
            let dir = entry.path();
            let Some(name) = dir.file_name().and_then(|n| n.to_str()).map(str::to_string) else {
                continue;
            };
            let Ok(all) = std::fs::read_to_string(dir.join("all.html")) else {
                continue;
            };
            for (href, text) in links_in(&all) {
                if text.is_empty() || href.starts_with('#') || href.starts_with("..") {
                    continue;
                }
                index.add(format!("{name}::{text}"), format!("{name}/{href}"));
            }
            index.modules(&name, &dir, &name);
        }
        if index.items.is_empty() {
            return Err(format!(
                "book-links: no crate documented in {}: `make book` builds it before the book",
                docs.display()
            ));
        }
        Ok(index)
    }

    /// Records that `path` is documented on `file` (an item may have several
    /// pages: `zeste::Model` is a trait and a derive).
    pub(crate) fn add(&mut self, path: String, file: String) {
        let kind = kind_of(&file).to_string();
        let items = self.items.entry(path).or_default();
        if !items.iter().any(|i| i.file == file) {
            items.push(Item { file, kind });
        }
    }

    /// A module's page, its sub-modules and its re-exports.
    fn modules(&mut self, path: &str, dir: &Path, rel: &str) {
        let page = format!("{rel}/index.html");
        let Ok(html) = std::fs::read_to_string(self.docs.join(&page)) else {
            return;
        };
        self.add(path.to_string(), page);
        // `<dt id="reexport.query"><code>pub use <a href="../zeste_query/index.html">…</a> as query;</code></dt>`,
        // or the crate's name as text (`unlinked_crate`).
        let mut rest = html.as_str();
        while let Some(at) = rest.find("<dt id=\"reexport.") {
            rest = &rest[at + "<dt id=\"reexport.".len()..];
            let name = rest.split('"').next().unwrap_or("").to_string();
            let code = rest.split("</code>").next().unwrap_or("");
            if code.contains("::*") {
                continue;
            }
            let target = match links_in(code).pop() {
                Some((href, _)) => normalize(&format!("{rel}/{href}")),
                None => match unlinked_crate(code) {
                    Some(krate) => format!("{krate}/index.html"),
                    None => continue,
                },
            };
            if !self.docs.join(&target).is_file() {
                continue;
            }
            let alias = format!("{path}::{name}");
            match target.strip_suffix("/index.html") {
                Some(module) => {
                    self.aliases.insert(alias, module.replace('/', "::"));
                }
                None => self.add(alias, target),
            }
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let sub = entry.path();
            if !sub.is_dir() {
                continue;
            }
            if let Some(name) = sub.file_name().and_then(|n| n.to_str()) {
                self.modules(&format!("{path}::{name}"), &sub, &format!("{rel}/{name}"));
            }
        }
    }

    /// `name` is a documented crate, or a module re-exported as one.
    pub(crate) fn is_crate(&self, name: &str) -> bool {
        self.items.contains_key(name) || self.aliases.contains_key(name)
    }

    /// The items a path names, re-exported modules followed.
    pub(crate) fn lookup(&self, path: &str, kind: Option<&str>, depth: usize) -> Vec<Item> {
        if let Some(items) = self.items.get(path) {
            let items: Vec<Item> = items
                .iter()
                .filter(|i| kind.is_none_or(|k| i.kind == k))
                .cloned()
                .collect();
            if !items.is_empty() {
                return items;
            }
        }
        if depth > 8 {
            return Vec::new();
        }
        let segments: Vec<&str> = path.split("::").collect();
        for n in (1..=segments.len()).rev() {
            if let Some(target) = self.aliases.get(&segments[..n].join("::")) {
                let mut rewritten = target.clone();
                for segment in &segments[n..] {
                    rewritten.push_str("::");
                    rewritten.push_str(segment);
                }
                return self.lookup(&rewritten, kind, depth + 1);
            }
        }
        Vec::new()
    }
}

/// The `href`s of a piece of HTML, with the text of their link.
pub(crate) fn links_in(html: &str) -> Vec<(String, String)> {
    let mut links = Vec::new();
    let mut rest = html;
    while let Some(at) = rest.find("<a ").or_else(|| rest.find("<a\t")) {
        rest = &rest[at..];
        let tag_end = rest.find('>').unwrap_or(rest.len());
        let tag = &rest[..tag_end];
        rest = &rest[tag_end.min(rest.len())..];
        let Some(h) = tag.find("href=\"") else {
            continue;
        };
        let href = tag[h + 6..].split('"').next().unwrap_or("").to_string();
        let text = rest
            .get(1..)
            .and_then(|r| r.split("</a>").next())
            .unwrap_or("")
            .to_string();
        links.push((href, text));
    }
    links
}

/// The crate of a re-export rustdoc wrote as text, not as a link
/// (`pub use zeste_api as api;`, in a documentation built in pieces): its
/// name, when it is one word.
fn unlinked_crate(code: &str) -> Option<&str> {
    let (_, used) = code.split_once("pub use ")?;
    let (krate, _) = used.split_once(" as ")?;
    let word = !krate.is_empty() && krate.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    word.then_some(krate)
}

/// `zeste/../zeste_query/index.html` → `zeste_query/index.html`.
pub(crate) fn normalize(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            ".." => {
                parts.pop();
            }
            "." | "" => {}
            _ => parts.push(part),
        }
    }
    parts.join("/")
}

/// rustdoc's file names say what an item is: `struct.Query.html`.
pub(crate) fn kind_of(file: &str) -> &str {
    let name = file.rsplit('/').next().unwrap_or(file);
    if name == "index.html" {
        return "mod";
    }
    name.split('.').next().unwrap_or("")
}
