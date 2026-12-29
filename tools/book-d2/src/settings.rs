//! The settings of `[preprocessor.d2]` in `book.toml`, the `d2` binary
//! found, and the link in `src/` that publishes the cache with the book.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::{LAYOUTS, THEMES};

/// What `book.toml` says, checked, and the `d2` binary.
#[derive(Debug)]
pub(crate) struct Settings {
    /// The `d2` binary, found.
    pub(crate) d2: PathBuf,
    /// What says which `d2` it is, in the hash: its path, size and date.
    pub(crate) identity: String,
    /// Where the SVGs are kept.
    pub(crate) cache: PathBuf,
    /// The folder of `src/` the cache is published as (a link).
    pub(crate) output_dir: String,
    pub(crate) layout: String,
    pub(crate) pad: u64,
    /// mdbook theme → D2 theme.
    pub(crate) themes: Vec<(String, u64)>,
    /// The figure's class.
    pub(crate) class: String,
    /// The prefix of each drawing's class, before its theme's name.
    pub(crate) theme_class: String,
    /// Each drawing is a link to its SVG, to see it at its full size.
    pub(crate) link: bool,
}

impl Settings {
    /// The settings of `[preprocessor.d2]`, without the binary.
    pub(crate) fn read(root: &Path, table: &Value) -> Result<Settings, String> {
        let text = |key: &str, default: &str| -> Result<String, String> {
            match &table[key] {
                Value::Null => Ok(default.to_owned()),
                Value::String(value) => Ok(value.clone()),
                _ => Err(format!("book-d2: book.toml's `{key}` is not a string")),
            }
        };
        let cache = root.join(text("cache", "../target/book-d2")?);
        let layout = text("layout", "tala")?;
        if !LAYOUTS.contains(&layout.as_str()) {
            return Err(format!(
                "book-d2: book.toml's layout `{layout}` is not one of {}",
                LAYOUTS.join(", ")
            ));
        }
        let output_dir = text("output-dir", "d2")?;
        if output_dir.is_empty() || output_dir.contains(['/', '\\']) || output_dir.starts_with('.')
        {
            return Err(format!(
                "book-d2: book.toml's output-dir `{output_dir}` is not the name of a folder of src/"
            ));
        }
        let pad = match &table["pad"] {
            Value::Null => 20,
            value => value
                .as_u64()
                .ok_or("book-d2: book.toml's `pad` is not a number of pixels")?,
        };
        let themes = themes(&table["themes"])?;
        let link = match &table["link"] {
            Value::Null => true,
            value => value
                .as_bool()
                .ok_or("book-d2: book.toml's `link` is not true or false")?,
        };
        Ok(Settings {
            d2: PathBuf::from("d2"),
            identity: String::new(),
            cache: cache.canonicalize().unwrap_or(cache),
            output_dir,
            layout,
            pad,
            themes,
            class: text("class", "d2")?,
            theme_class: text("theme-class", "d2-")?,
            link,
        })
    }

    /// Finds the `d2` binary: a path, or a name looked for on `PATH`.
    pub(crate) fn locate_d2(&mut self, d2: &str) -> Result<(), String> {
        let missing = || {
            format!(
                "book-d2: cannot find `{d2}`: the book's diagrams are drawn by D2 \
                 (https://d2lang.com/tour/install), which must be installed to build it \
                 (or named by `d2` in book.toml's [preprocessor.d2])"
            )
        };
        let found = if d2.contains('/') {
            Some(PathBuf::from(d2)).filter(|p| p.is_file())
        } else {
            std::env::var_os("PATH")
                .iter()
                .flat_map(std::env::split_paths)
                .map(|dir| dir.join(d2))
                .find(|path| path.is_file())
        };
        let found = found.ok_or_else(missing)?;
        let meta =
            std::fs::metadata(&found).map_err(|e| format!("book-d2: {}: {e}", found.display()))?;
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        self.identity = format!("{} {} {modified}", found.display(), meta.len());
        self.d2 = found;
        Ok(())
    }
}

/// `themes` of `[preprocessor.d2]`: mdbook theme → D2 theme, mdbook's own
/// first in their order; THEMES when it is not set.
fn themes(table: &Value) -> Result<Vec<(String, u64)>, String> {
    match table {
        Value::Null => Ok(THEMES.iter().map(|(n, t)| ((*n).to_owned(), *t)).collect()),
        Value::Object(map) => {
            let mut themes = Vec::new();
            // mdbook's own first, in their order; the others after.
            let known: Vec<&str> = THEMES.iter().map(|(n, _)| *n).collect();
            let mut names: Vec<&String> = map.keys().collect();
            names.sort_by_key(|n| known.iter().position(|k| k == n).unwrap_or(known.len()));
            for name in names {
                let theme = map[name].as_u64().ok_or_else(|| {
                    format!("book-d2: book.toml's theme for `{name}` is not a D2 theme's number")
                })?;
                themes.push((name.clone(), theme));
            }
            if themes.is_empty() {
                return Err("book-d2: book.toml's `themes` is empty".into());
            }
            Ok(themes)
        }
        _ => Err("book-d2: book.toml's `themes` is not a table".into()),
    }
}

/// `src/<output-dir>`, a link to the cache, so that mdbook copies the SVGs
/// into the book it builds. A folder of that name that is not a link is
/// left alone, and said.
pub(crate) fn publish(src: &Path, name: &str, cache: &Path) -> Result<(), String> {
    let link = src.join(name);
    match std::fs::read_link(&link) {
        Ok(to) if to == cache => return Ok(()),
        Ok(_) => {
            let _ = std::fs::remove_file(&link);
        }
        Err(_) if link.exists() => {
            return Err(format!(
                "book-d2: {} is there and is not a link: book-d2 publishes its cache there \
                 (`output-dir` in book.toml names another folder)",
                link.display()
            ));
        }
        Err(_) => {}
    }
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(cache, &link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_dir(cache, &link);
    made.map_err(|e| {
        format!(
            "book-d2: cannot link {} to {}: {e}",
            link.display(),
            cache.display()
        )
    })
}
