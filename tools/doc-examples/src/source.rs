//! The lines a block is copied from: those of a file between
//! `// ANCHOR: name` and `// ANCHOR_END: name`.

use std::path::Path;

/// The lines of `source` (`path#anchor`), as a block shows them: the
/// markers of other anchors left out, the indentation they share removed.
pub fn lines(source: &str, repo: &Path) -> Result<Vec<String>, String> {
    let (path, anchor) = source
        .split_once('#')
        .ok_or_else(|| format!("`{source}` names no part of its file: write `path#anchor`"))?;
    let text = std::fs::read_to_string(repo.join(path)).map_err(|e| format!("`{path}`: {e}"))?;
    let found = anchored(&text, anchor).map_err(|e| format!("`{path}`: {e}"))?;
    Ok(dedented(&found))
}

/// The lines between the two markers.
fn anchored<'a>(text: &'a str, anchor: &str) -> Result<Vec<&'a str>, String> {
    let mut lines = text.lines();
    if !lines.any(|line| marker(line) == Some(("ANCHOR:", anchor))) {
        return Err(format!("no `// ANCHOR: {anchor}` in it"));
    }
    let mut out = Vec::new();
    for line in lines {
        match marker(line) {
            Some(("ANCHOR_END:", name)) if name == anchor => {
                return if out.iter().all(|line: &&str| line.trim().is_empty()) {
                    Err(format!("nothing in its anchor `{anchor}`"))
                } else {
                    Ok(out)
                };
            }
            Some(_) => {}
            None => out.push(line),
        }
    }
    Err(format!("no `// ANCHOR_END: {anchor}` after its start"))
}

/// An anchor's marker: `ANCHOR:` or `ANCHOR_END:`, and its name.
fn marker(line: &str) -> Option<(&'static str, &str)> {
    let text = line.trim().strip_prefix("// ")?;
    ["ANCHOR:", "ANCHOR_END:"]
        .into_iter()
        .find_map(|kind| Some((kind, text.strip_prefix(kind)?.trim())))
}

/// The lines without the indentation they all have, nor the blank ones at
/// both ends.
fn dedented(lines: &[&str]) -> Vec<String> {
    let shared = lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start_matches(' ').len())
        .min()
        .unwrap_or(0);
    let mut out: Vec<String> = lines
        .iter()
        .map(|line| line.get(shared..).unwrap_or("").trim_end().to_owned())
        .collect();
    while out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    let blank = out.iter().take_while(|line| line.is_empty()).count();
    out.split_off(blank)
}
