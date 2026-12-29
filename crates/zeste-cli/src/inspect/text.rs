//! Small helpers of the text inspect writes: a TOML string and key
//! (`quoted`, `key`), and `use` lines grouped by module (`group_uses`).

use std::collections::{BTreeMap, BTreeSet};

/// A TOML basic string: `"…"`, its quotes, backslashes and new lines
/// escaped.
pub(super) fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A TOML key: bare when it can be (`catalog_family`), else quoted
/// (`"normalize(text)"`).
pub(super) fn key(text: &str) -> String {
    let bare = !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    match bare {
        true => text.to_owned(),
        false => quoted(text),
    }
}

/// `use a::b::{C, D};` lines, one per module.
pub(super) fn group_uses(uses: &BTreeSet<&str>) -> Vec<String> {
    let mut by_module: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for path in uses {
        let (module, item) = path.rsplit_once("::").unwrap();
        by_module.entry(module).or_default().push(item);
    }
    by_module
        .into_iter()
        .map(|(module, items)| match items.as_slice() {
            [one] => format!("use {module}::{one};"),
            _ => format!("use {module}::{{{}}};", items.join(", ")),
        })
        .collect()
}
