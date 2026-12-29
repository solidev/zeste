//! `[workspace.metadata.zeste]` in the workspace's `Cargo.toml`: what the
//! macros read when they expand (`app`, `languages`), found by walking up
//! from the crate being built.
//!
//! A value read here is part of the code: an expansion that used it writes
//! [`tracked`], so that a change of the file rebuilds the crate.

use std::path::PathBuf;

use proc_macro2::TokenStream;
use quote::quote;

/// The manifest that holds `[workspace.metadata.zeste]`, and its text: the
/// first such `Cargo.toml` from the crate's folder up.
pub fn manifest() -> Option<(PathBuf, String)> {
    let mut dir = std::env::var_os("CARGO_MANIFEST_DIR").map(PathBuf::from);
    while let Some(at) = dir {
        let path = at.join("Cargo.toml");
        if let Ok(text) = std::fs::read_to_string(&path)
            && text
                .lines()
                .any(|line| line.trim() == "[workspace.metadata.zeste]")
        {
            return Some((path, text));
        }
        dir = at.parent().map(std::path::Path::to_path_buf);
    }
    None
}

/// The text after `key =` in `[workspace.metadata.zeste]`, an array or an
/// inline table read to its closing bracket across lines.
pub fn value(manifest: &str, key: &str) -> Option<String> {
    section_value(manifest, "[workspace.metadata.zeste]", key)
}

/// The text after `key =` in the table `section` (`[package.metadata.zeste]`).
pub fn section_value(manifest: &str, section: &str, key: &str) -> Option<String> {
    let mut inside = false;
    let mut lines = manifest.lines();
    while let Some(line) = lines.next() {
        let line = line.trim();
        if line.starts_with('[') && !inside {
            inside = line == section;
            continue;
        }
        if inside && line.starts_with('[') && line.ends_with(']') && !line.contains('=') {
            inside = line == section;
            continue;
        }
        let Some((name, rest)) = line.split_once('=') else {
            continue;
        };
        if !inside || name.trim() != key {
            continue;
        }
        let mut value = strip_comment(rest).trim().to_owned();
        let close = match value.chars().next() {
            Some('[') => Some(']'),
            Some('{') => Some('}'),
            _ => None,
        };
        if let Some(close) = close {
            while !value.contains(close) {
                let Some(next) = lines.next() else { break };
                value.push(' ');
                value.push_str(strip_comment(next).trim());
            }
        }
        return Some(value);
    }
    None
}

/// A line without its comment (a `#` outside quotes).
fn strip_comment(line: &str) -> &str {
    let mut quoted = false;
    for (at, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '#' if !quoted => return &line[..at],
            _ => {}
        }
    }
    line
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

/// `app = "…"`.
pub fn app(manifest: &str) -> Option<String> {
    value(manifest, "app").map(|v| v.trim_matches('"').to_owned())
}

/// What makes the crate rebuilt when `path` changes: rustc tracks the
/// files a crate includes.
pub fn tracked(path: &std::path::Path) -> TokenStream {
    let path = path.display().to_string();
    quote!(
        const _: &[u8] = ::core::include_bytes!(#path);
    )
}

/// The application's languages: `[workspace.metadata.zeste] languages`,
/// checked (two to five lower-case letters or `_`, each once, one at
/// least), and the manifest they are read from.
pub fn languages() -> Result<(Vec<String>, PathBuf), String> {
    let missing = "the languages are said in the workspace's Cargo.toml: `languages = [\"fr\", \
                   \"en\"]` in `[workspace.metadata.zeste]`, the master first";
    let (path, text) = manifest().ok_or(missing)?;
    let codes = strings(&value(&text, "languages").ok_or(missing)?);
    check_codes(&codes)?;
    Ok((codes, path))
}

/// Each language's full-text configuration, in the order of `codes`:
/// `[workspace.metadata.zeste] text_search = { fr = "french" }`, `simple`
/// for a language it does not name.
pub fn text_search(codes: &[String]) -> Vec<String> {
    let table = manifest()
        .and_then(|(_, text)| value(&text, "text_search"))
        .unwrap_or_default();
    let pairs: Vec<(String, String)> = table
        .trim_matches(|c| c == '{' || c == '}')
        .split(',')
        .filter_map(|pair| {
            let (code, config) = pair.split_once('=')?;
            Some((
                code.trim().to_owned(),
                config.trim().trim_matches('"').to_owned(),
            ))
        })
        .collect();
    codes
        .iter()
        .map(|code| {
            pairs
                .iter()
                .find(|(c, _)| c == code)
                .map_or_else(|| "simple".to_owned(), |(_, config)| config.clone())
        })
        .collect()
}

/// Codes of two to five lower-case letters or `_`, each once, one at
/// least.
pub fn check_codes(codes: &[String]) -> Result<(), String> {
    if codes.is_empty() {
        return Err("`languages` names one language at least, the master first".to_owned());
    }
    for (at, code) in codes.iter().enumerate() {
        let shaped = (2..=5).contains(&code.len())
            && code.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
            && !code.starts_with('_');
        if !shaped {
            return Err(format!(
                "`{code}` is not a language's code: two to five lower-case letters (`fr`, `pt_br`)"
            ));
        }
        if codes[..at].contains(code) {
            return Err(format!("`languages` names `{code}` twice"));
        }
    }
    Ok(())
}

/// A code as a variant's name: `pt_br` is `PtBr`.
pub fn variant(code: &str) -> String {
    code.split('_')
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = "[workspace]\nmembers = []\n\n[workspace.metadata.zeste]\n\
        app = \"sample\" # the application\ncrates = \"x\"\nlanguages = [\n  \"fr\", # master\n  \"en\",\n]\n\
        text_search = { fr = \"french\", en = \"english\" }\n\n[profile.dev]\napp = \"no\"\n";

    #[test]
    fn values_of_the_section() {
        assert_eq!(app(MANIFEST).as_deref(), Some("sample"));
        assert_eq!(app("[package]\napp = \"no\"\n"), None);
        let languages = value(MANIFEST, "languages").unwrap();
        assert_eq!(strings(&languages), ["fr", "en"]);
        let search = value(MANIFEST, "text_search").unwrap();
        assert_eq!(strings(&search), ["french", "english"]);
        assert_eq!(value(MANIFEST, "nothing"), None);
    }

    #[test]
    fn codes_are_checked() {
        let codes = |list: &[&str]| list.iter().map(|c| (*c).to_owned()).collect::<Vec<_>>();
        assert!(check_codes(&codes(&["fr", "en", "pt_br"])).is_ok());
        assert!(
            check_codes(&codes(&[]))
                .unwrap_err()
                .contains("one language at least")
        );
        assert!(
            check_codes(&codes(&["FR"]))
                .unwrap_err()
                .contains("not a language's code")
        );
        assert!(
            check_codes(&codes(&["fr", "fr"]))
                .unwrap_err()
                .contains("twice")
        );
        assert_eq!(variant("pt_br"), "PtBr");
        assert_eq!(variant("fr"), "Fr");
    }
}
