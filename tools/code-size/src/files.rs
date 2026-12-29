//! The files measured: every Rust file under `crates/`, `tools/`,
//! `sample/` and `examples/`, each with its crate and its kind; what is not measured
//! (frozen compile-error modules, generated migrations, `target/`) left out.

use std::path::{Path, PathBuf};

use crate::measure::{self, Measured};

/// What a file is, for the thresholds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// `crates/*/src`, `tools/*/src`: the code the thresholds hold.
    Library,
    /// The code of the sample and the examples: the same thresholds, reported apart.
    Sample,
    /// Unit tests out in a file of their own (`foo/tests.rs`), integration
    /// tests (`tests/`), examples.
    Test,
}

/// A measured file, with its crate and kind.
pub struct File {
    /// From the workspace's root: `crates/zeste-db/src/lib.rs`.
    pub path: String,
    /// `zeste-db`, `book-d2`; `sample` or `sample/booking-api`,
    /// `examples/api`.
    pub krate: String,
    /// Which thresholds hold it.
    pub kind: Kind,
    /// What was measured.
    pub measured: Measured,
}

/// Every file measured, of `crates` (all when empty), from the current
/// folder (the workspace's root); a file that does not parse is said and
/// left out, one that cannot be read is an error.
pub fn measure_all(crates: &[String]) -> Result<Vec<File>, String> {
    let mut paths = Vec::new();
    for root in ["crates", "tools", "sample", "examples"] {
        walk(Path::new(root), &mut paths);
    }
    let mut files = Vec::new();
    for path in paths {
        let path = path.to_string_lossy().replace('\\', "/");
        let Some((krate, kind)) = classify(&path) else {
            continue;
        };
        if !crates.is_empty()
            && !crates
                .iter()
                .any(|c| krate == *c || krate.starts_with(&format!("{c}/")))
        {
            continue;
        }
        let src = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
        match measure::measure(&src) {
            Ok(measured) => files.push(File {
                path,
                krate,
                kind,
                measured,
            }),
            Err(e) => eprintln!("{path}: not measured: {e}"),
        }
    }
    Ok(files)
}

/// Every `.rs` file under `dir`, in order, `target` and hidden folders left.
fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if path.is_dir() {
            if name != "target" && !name.starts_with('.') {
                walk(&path, out);
            }
        } else if name.ends_with(".rs") {
            out.push(path);
        }
    }
}

/// A file's crate and kind; `None` for what is not measured: the frozen
/// compile-error modules (`src/*_checks.rs`: doc comments only) and the
/// migrations `zeste make` writes.
fn classify(path: &str) -> Option<(String, Kind)> {
    let parts: Vec<&str> = path.split('/').collect();
    if parts
        .iter()
        .any(|p| *p == "migrations" || *p == "models-migrations")
        && !parts.contains(&"src")
    {
        return None;
    }
    if let ["crates" | "tools", krate, rest @ ..] = parts.as_slice() {
        let kind = match rest {
            ["src", file] if file.ends_with("_checks.rs") && parts[0] == "crates" => return None,
            ["src", .., "tests.rs"] => Kind::Test,
            ["src", inner @ .., _] if inner.contains(&"tests") => Kind::Test,
            ["src", ..] => Kind::Library,
            ["tests" | "examples" | "benches", ..] => Kind::Test,
            _ => return None,
        };
        return Some((krate.to_string(), kind));
    }
    match parts.as_slice() {
        ["sample", "tests", ..] => Some(("sample".into(), Kind::Test)),
        ["sample", "crates", _, krate, "src", ..] => {
            Some((format!("sample/{krate}"), Kind::Sample))
        }
        ["sample", "crates", _, krate, "tests", ..] => {
            Some((format!("sample/{krate}"), Kind::Test))
        }
        ["sample", "src", ..] => Some(("sample".into(), Kind::Sample)),
        ["examples", krate, "src", ..] => Some((format!("examples/{krate}"), Kind::Sample)),
        ["examples", krate, "tests", ..] => Some((format!("examples/{krate}"), Kind::Test)),
        _ => None,
    }
}
