//! What `zeste check` says of the translations: per crate and language,
//! the messages without a translation (missing, empty or `fuzzy`), which
//! show the master's text until a translator writes theirs.

use zeste_po::Catalogue;

use super::workspace::{Package, Workspace};
use super::{crate_messages, read};

/// The warnings of the workspace around the current folder; none when
/// there is no workspace (an application run from elsewhere).
pub fn warnings() -> Vec<String> {
    let Some(workspace) = std::env::current_dir()
        .ok()
        .and_then(|d| Workspace::find(&d).ok())
    else {
        return Vec::new();
    };
    workspace
        .packages
        .iter()
        .flat_map(|package| package_warnings(package, &workspace.codes))
        .collect()
}

/// One crate's warnings: a line per language that misses translations.
pub fn package_warnings(package: &Package, codes: &[String]) -> Vec<String> {
    let found = crate_messages(package);
    if found.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for code in codes.iter().filter(|c| **c != package.master) {
        let path = package.file(code);
        let catalogue = read(&path).ok().flatten().unwrap_or_default();
        let mut missing: Vec<&str> = Vec::new();
        let mut seen: Vec<(Option<&str>, &str)> = Vec::new();
        for message in &found {
            let key = (message.context.as_deref(), message.id.as_str());
            if !seen.contains(&key) && !translated(&catalogue, key.0, key.1) {
                missing.push(key.1);
            }
            seen.push(key);
        }
        if !missing.is_empty() {
            out.push(line(&package.name, code, &missing));
        }
    }
    out
}

/// Whether the catalogue translates a message.
fn translated(catalogue: &Catalogue, context: Option<&str>, id: &str) -> bool {
    catalogue
        .find(context, id)
        .is_some_and(|e| e.is_translated())
}

/// `catalog-pages: 2 texts not translated into `en` (locale/en.po): …`.
fn line(name: &str, code: &str, missing: &[&str]) -> String {
    let mut shown: Vec<String> = missing
        .iter()
        .take(3)
        .map(|t| format!("\"{}\"", short(t)))
        .collect();
    if missing.len() > 3 {
        shown.push("…".to_owned());
    }
    let texts = if missing.len() == 1 { "text" } else { "texts" };
    format!(
        "translations: {name}: {} {texts} not translated into `{code}` (locale/{code}.po), \
         its master's shown: {}; `zeste messages`, then a translator",
        missing.len(),
        shown.join(", ")
    )
}

/// A text cut to 40 characters, on one line.
fn short(text: &str) -> String {
    let line = text.replace('\n', " ");
    match line.chars().count() > 40 {
        true => format!("{}…", line.chars().take(40).collect::<String>()),
        false => line,
    }
}
