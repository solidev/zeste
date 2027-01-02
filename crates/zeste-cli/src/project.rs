//! The project the tool is run in: its workspace, its application crate,
//! where its domains are.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use serde_json::Value;
use zeste_db::migrations::Domain;

use crate::Result;
use crate::names::{LAYERS, krate};

/// A project the tool works in: a workspace whose manifest has
/// `[workspace.metadata.zeste]`, as `zeste new` writes it.
pub struct Project {
    /// The folder of the workspace's manifest.
    pub root: PathBuf,
    /// The application's package.
    pub app: String,
    /// Where the domains are: `<crates>/<domain>/<domain>-<layer>`.
    pub crates: PathBuf,
}

impl Project {
    /// The project of the current folder, or of one above it.
    pub fn find() -> Result<Project> {
        let start = std::env::current_dir()?;
        let mut dir = start.as_path();
        loop {
            let manifest = dir.join("Cargo.toml");
            if manifest.is_file() {
                let text = std::fs::read_to_string(&manifest)?;
                let document: toml_edit::DocumentMut = text
                    .parse()
                    .map_err(|e| format!("{}: {e}", manifest.display()))?;
                if let Some(zeste) = document
                    .get("workspace")
                    .and_then(|w| w.get("metadata"))
                    .and_then(|m| m.get("zeste"))
                {
                    let app = zeste
                        .get("app")
                        .and_then(|a| a.as_str())
                        .ok_or_else(|| {
                            format!(
                                "{}: [workspace.metadata.zeste] has no `app`",
                                manifest.display()
                            )
                        })?
                        .to_owned();
                    let crates = zeste
                        .get("crates")
                        .and_then(|c| c.as_str())
                        .unwrap_or("crates");
                    return Ok(Project {
                        root: dir.to_owned(),
                        app,
                        crates: dir.join(crates),
                    });
                }
            }
            match dir.parent() {
                Some(parent) => dir = parent,
                None => {
                    return Err(format!(
                        "not in a zeste project: no Cargo.toml with [workspace.metadata.zeste] in {} \
                         or above it (`zeste new` creates one)",
                        start.display()
                    )
                    .into());
                }
            }
        }
    }

    /// The folder of a domain's layer.
    pub fn layer_dir(&self, domain: &str, layer: &str) -> PathBuf {
        self.crates.join(domain).join(krate(domain, layer))
    }

    /// The layers a domain has, from the bottom.
    pub fn layers(&self, domain: &str) -> Vec<&'static str> {
        LAYERS
            .into_iter()
            .filter(|layer| self.layer_dir(domain, layer).join("Cargo.toml").is_file())
            .collect()
    }

    /// The domains, by their folders.
    pub fn domains(&self) -> Vec<String> {
        let mut out: Vec<String> = std::fs::read_dir(&self.crates)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.path().is_dir())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|domain| !self.layers(domain).is_empty())
            .collect();
        out.sort();
        out
    }

    /// Writes the index of the migrations (`migrations/embedded.rs`) of
    /// each models crate that calls `domain!` and has none, which would
    /// not compile: a crate written by hand, a folder emptied to be made
    /// again. It lists the migrations the folder has, if any. Answers the
    /// files written, below the project's root.
    pub fn write_missing_indexes(&self) -> Result<Vec<PathBuf>> {
        let mut out = Vec::new();
        for domain in self.domains() {
            let dir = self.layer_dir(&domain, "models");
            let index = dir.join("migrations").join("embedded.rs");
            let source = std::fs::read_to_string(dir.join("src/lib.rs")).unwrap_or_default();
            if index.is_file() || !source.contains("domain!(") {
                continue;
            }
            let folder = Domain::new(&domain, dir.join("migrations"), Vec::new());
            zeste_db::migrations::write_indexes(&[folder])?;
            out.push(index.strip_prefix(&self.root).unwrap_or(&index).to_owned());
        }
        Ok(out)
    }

    /// The workspace's packages, from `cargo metadata`, without building.
    pub fn metadata(&self, deps: bool) -> Result<Value> {
        let mut command = Command::new(cargo());
        command
            .args(["metadata", "--format-version", "1"])
            .current_dir(&self.root);
        if !deps {
            command.arg("--no-deps");
        }
        let output = command.output()?;
        if !output.status.success() {
            return Err(format!(
                "cargo metadata failed:\n{}",
                String::from_utf8_lossy(&output.stderr)
            )
            .into());
        }
        Ok(serde_json::from_slice(&output.stdout)?)
    }

    /// The folder of the application's package.
    pub fn app_dir(&self) -> Result<PathBuf> {
        // The usual places first, without asking cargo.
        for candidate in [self.root.join("app"), self.root.join(&self.app)] {
            if package_name(&candidate).as_deref() == Some(self.app.as_str()) {
                return Ok(candidate);
            }
        }
        let metadata = self.metadata(false)?;
        for package in metadata["packages"].as_array().into_iter().flatten() {
            if package["name"] == self.app.as_str()
                && let Some(manifest) = package["manifest_path"].as_str()
            {
                return Ok(Path::new(manifest).parent().unwrap().to_owned());
            }
        }
        Err(format!(
            "the application's package `{}` is not in the workspace",
            self.app
        )
        .into())
    }

    /// What `.env` gives, for the variables not already set.
    pub fn env(&self) -> Result<BTreeMap<String, String>> {
        let path = self.root.join(".env");
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Ok(BTreeMap::new());
        };
        Ok(parse_env(&text)
            .into_iter()
            .filter(|(key, _)| std::env::var_os(key).is_none())
            .collect())
    }
}

/// The name of the package of a folder, if it has one.
pub fn package_name(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("Cargo.toml")).ok()?;
    let document: toml_edit::DocumentMut = text.parse().ok()?;
    Some(document.get("package")?.get("name")?.as_str()?.to_owned())
}

/// `KEY=value` lines; `#` comments, `export `, and quotes are understood.
pub fn parse_env(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            let line = line.strip_prefix("export ").unwrap_or(line);
            let (key, value) = line.split_once('=')?;
            let value = value.trim();
            let value = match (value.chars().next(), value.chars().last()) {
                (Some(q @ ('"' | '\'')), Some(end)) if value.len() >= 2 && q == end => {
                    &value[1..value.len() - 1]
                }
                _ => value.split(" #").next().unwrap_or(value).trim(),
            };
            Some((key.trim().to_owned(), value.to_owned()))
        })
        .collect()
}

/// The cargo to run: the one that runs the tool (`CARGO`, set by `cargo
/// zeste`), or the first on the `PATH`.
pub fn cargo() -> OsString {
    std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into())
}

/// Formats the workspace at `root` (`cargo fmt --all`). A tool that writes
/// code calls it last; if rustfmt is not installed, or fails, it says so
/// and the files stay as written.
pub fn format(root: &Path) {
    match Command::new(cargo())
        .args(["fmt", "--all"])
        .current_dir(root)
        .status()
    {
        Ok(status) if status.success() => println!("  formatted (cargo fmt --all)"),
        Ok(status) => eprintln!("  cargo fmt --all failed ({status}): the files are not formatted"),
        Err(err) => eprintln!("  cargo fmt could not run ({err}): the files are not formatted"),
    }
}

/// Runs a command of the application: `cargo run -q -p <app> -- <args>`,
/// with `.env` as environment.
pub fn run_app(args: &[OsString]) -> Result<ExitCode> {
    let project = Project::find()?;
    for written in project.write_missing_indexes()? {
        eprintln!(
            "  wrote {}: the crate does not compile without it",
            written.display()
        );
    }
    let status = Command::new(cargo())
        .args(["run", "-q", "-p", &project.app, "--"])
        .args(args)
        .envs(project.env()?)
        .current_dir(&project.root)
        .status()?;
    Ok(match status.code() {
        Some(0) => ExitCode::SUCCESS,
        Some(code) => ExitCode::from(u8::try_from(code).unwrap_or(1)),
        None => ExitCode::FAILURE,
    })
}

/// The path from the folder `from` to `to`, both absolute.
pub fn relative(from: &Path, to: &Path) -> PathBuf {
    let from: Vec<_> = from.components().collect();
    let to: Vec<_> = to.components().collect();
    let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut out = PathBuf::new();
    for _ in common..from.len() {
        out.push("..");
    }
    for component in &to[common..] {
        out.push(component);
    }
    out
}

/// A path written in a manifest: always with `/`.
pub fn manifest_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
mod tests;
