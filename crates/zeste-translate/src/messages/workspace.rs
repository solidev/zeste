//! The workspace `zeste messages` and `zeste check` read: its languages
//! (`[workspace.metadata.zeste] languages`), its crates (`cargo metadata`)
//! and each crate's master (`[package.metadata.zeste] source_language`, else
//! the workspace's first language).

use std::path::{Path, PathBuf};

/// The workspace around a folder.
pub struct Workspace {
    /// The application's languages, the master first.
    pub codes: Vec<String>,
    /// Its crates, in `cargo metadata`'s order.
    pub packages: Vec<Package>,
    /// The application's crate (`[workspace.metadata.zeste] app`).
    pub app: Option<String>,
}

/// One crate of the workspace.
pub struct Package {
    /// Its name (`catalog-pages`).
    pub name: String,
    /// The folder of its `Cargo.toml`.
    pub dir: PathBuf,
    /// The language its texts are written in.
    pub master: String,
    /// Where its targets' sources are: a folder (`src/`, `tests/`) or a
    /// file (`build.rs`).
    pub sources: Vec<PathBuf>,
    /// Whether it is a library's catalogue (it says its
    /// `source_language`): it lists its texts in `locale/<crate>.pot`.
    pub library: bool,
}

impl Package {
    /// Its `locale/<code>.po`.
    pub fn file(&self, code: &str) -> PathBuf {
        self.dir.join("locale").join(format!("{code}.po"))
    }

    /// The languages it has a catalogue for: every language but its
    /// master, then its master (the ids' file).
    pub fn catalogues<'a>(&'a self, codes: &'a [String]) -> impl Iterator<Item = &'a str> {
        codes
            .iter()
            .map(String::as_str)
            .filter(|c| *c != self.master)
            .chain(std::iter::once(self.master.as_str()))
    }
}

impl Workspace {
    /// The workspace whose `Cargo.toml` says `[workspace.metadata.zeste]`,
    /// from `from` up.
    pub fn find(from: &Path) -> Result<Workspace, String> {
        let manifest = from
            .ancestors()
            .map(|dir| dir.join("Cargo.toml"))
            .find(|path| {
                std::fs::read_to_string(path)
                    .is_ok_and(|t| t.lines().any(|l| l.trim() == "[workspace.metadata.zeste]"))
            })
            .ok_or("no workspace here: no Cargo.toml says `[workspace.metadata.zeste]`")?;
        let text = std::fs::read_to_string(&manifest).map_err(|e| e.to_string())?;
        let codes = section_value(&text, "[workspace.metadata.zeste]", "languages")
            .map(|v| strings(&v))
            .filter(|codes| !codes.is_empty())
            .ok_or("the workspace's Cargo.toml says no `languages`")?;
        let packages = packages(&manifest)?
            .into_iter()
            .map(|(name, dir, sources)| {
                let own = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap_or_default();
                let source = section_value(&own, "[package.metadata.zeste]", "source_language")
                    .map(|v| v.trim().trim_matches('"').to_owned());
                Package {
                    name,
                    dir,
                    library: source.is_some(),
                    master: source.unwrap_or_else(|| codes[0].clone()),
                    sources,
                }
            })
            .collect();
        let app = section_value(&text, "[workspace.metadata.zeste]", "app")
            .map(|v| v.trim().trim_matches('"').to_owned());
        Ok(Workspace {
            codes,
            packages,
            app,
        })
    }
}

/// A crate as `cargo metadata` lists it: its name, its folder, its
/// targets' sources.
type Listed = (String, PathBuf, Vec<PathBuf>);

/// The workspace's crates, by `cargo metadata --no-deps`.
fn packages(manifest: &Path) -> Result<Vec<Listed>, String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let output = std::process::Command::new(cargo)
        .args([
            "metadata",
            "--no-deps",
            "--format-version",
            "1",
            "--manifest-path",
        ])
        .arg(manifest)
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "cargo metadata: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).map_err(|e| format!("cargo metadata: {e}"))?;
    let packages = value["packages"].as_array().cloned().unwrap_or_default();
    Ok(packages
        .iter()
        .filter_map(|p| {
            let name = p["name"].as_str()?.to_owned();
            let dir = Path::new(p["manifest_path"].as_str()?).parent()?.to_owned();
            let targets = p["targets"].as_array().cloned().unwrap_or_default();
            let sources = sources(&dir, &targets);
            Some((name, dir, sources))
        })
        .collect())
}

/// Where the targets' sources are: each target's folder, or its file when
/// it sits in the crate's own folder (`build.rs`).
fn sources(dir: &Path, targets: &[serde_json::Value]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = targets
        .iter()
        .filter_map(|t| {
            let file = PathBuf::from(t["src_path"].as_str()?);
            let folder = file.parent()?.to_owned();
            Some(if folder == dir { file } else { folder })
        })
        .collect();
    out.sort();
    out.dedup();
    out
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
