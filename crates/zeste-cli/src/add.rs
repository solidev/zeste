//! `zeste add domain|layer|model|resource`: what the tool adds to a
//! project. A file that exists is never overwritten.
//!
//! - `domain.rs`: a domain, a layer's crate, mounted in `app()`;
//! - `model.rs`: a model's struct in its models crate;
//! - `resource.rs`: a resource's folder in its api crate;
//!
//! Here, `run` (the subcommand to its function) and what they share with
//! `zeste new` and `inspect`: a file written once, a Rust file edited or
//! the line to add said, a path shown from where the tool runs.

use std::path::{Path, PathBuf};

use crate::edit::Refused;
use crate::project::Project;
use crate::{Add, Result};

mod domain;
mod model;
pub mod resource;

pub use domain::{domain, layer, unmounted_layer};

/// `zeste add …`: in the project of the current folder, the subcommand's
/// function.
pub fn run(add: &Add) -> Result {
    let project = Project::find()?;
    match add {
        Add::Domain { name, layers } => domain(&project, name, layers),
        Add::Layer { domain, layer } => self::layer(&project, domain, layer),
        Add::Model {
            domain,
            name,
            fields,
            bare,
        } => model::model(&project, domain, name, fields, *bare),
        Add::Resource {
            domain,
            model,
            rule,
            path,
            models,
            bare,
        } => resource::resource(
            &project,
            domain,
            model,
            *rule,
            path.as_deref(),
            models.as_deref(),
            *bare,
        ),
        Add::External(args) => crate::external::run_add(args),
    }
}

/// Writes a new file; refuses to overwrite one.
pub fn write_new(path: &Path, text: &str) -> Result {
    if path.exists() {
        return Err(format!(
            "{} exists: the tool never overwrites a file",
            path.display()
        )
        .into());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    println!("  wrote {}", shown(path));
    Ok(())
}

/// A path as the tool prints it: from the current folder when it is under
/// it, whole otherwise.
pub fn shown(path: &Path) -> String {
    let here = std::env::current_dir().unwrap_or_default();
    match path.strip_prefix(&here) {
        Ok(relative) => relative.display().to_string(),
        Err(_) => path.display().to_string(),
    }
}

/// A Rust file edited by `change`, or, when it is not as the tool wrote it,
/// left alone with the line to add printed.
pub fn edit_rust(
    path: &Path,
    what: &str,
    change: impl FnOnce(&str) -> std::result::Result<String, Refused>,
) -> Result {
    let source = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    match change(&source) {
        Ok(out) if out == source => Ok(()),
        Ok(out) => {
            std::fs::write(path, out)?;
            println!("  edited {}", shown(path));
            Ok(())
        }
        Err(why) => {
            println!(
                "  NOT edited {}: {why}.\n  Add it by hand: {what}",
                shown(path)
            );
            Ok(())
        }
    }
}

/// The `.rs` files under a folder, its subfolders' too; none when it cannot
/// be read.
pub fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(rust_files(&path));
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
    out
}
