//! Manifests, edited with `toml_edit` (comments and order kept): a path
//! dependency added, or a dependency copied as another manifest has it.

use std::path::Path;

/// Reads a manifest for editing.
pub fn manifest(path: &Path) -> crate::Result<toml_edit::DocumentMut> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(text
        .parse()
        .map_err(|e| format!("{}: {e}", path.display()))?)
}

/// Adds `name = { path = "…" }` to the `[dependencies]` of a manifest, if
/// it does not have it. Returns whether it changed.
pub fn add_path_dependency(manifest_path: &Path, name: &str, path: &str) -> crate::Result<bool> {
    let mut document = manifest(manifest_path)?;
    let dependencies = document
        .entry("dependencies")
        .or_insert(toml_edit::table())
        .as_table_mut()
        .ok_or("[dependencies] is not a table")?;
    if dependencies.contains_key(name) {
        return Ok(false);
    }
    let mut table = toml_edit::InlineTable::new();
    table.insert("path", path.into());
    dependencies.insert(name, toml_edit::value(table));
    std::fs::write(manifest_path, document.to_string())?;
    Ok(true)
}

/// Adds a dependency as another manifest has it (`jiff = { … }`).
pub fn copy_dependency(manifest_path: &Path, name: &str, from: &Path) -> crate::Result<bool> {
    let source = manifest(from)?;
    let Some(item) = source.get("dependencies").and_then(|d| d.get(name)) else {
        return Ok(false);
    };
    let mut document = manifest(manifest_path)?;
    let dependencies = document
        .entry("dependencies")
        .or_insert(toml_edit::table())
        .as_table_mut()
        .ok_or("[dependencies] is not a table")?;
    if dependencies.contains_key(name) {
        return Ok(false);
    }
    dependencies.insert(name, item.clone());
    std::fs::write(manifest_path, document.to_string())?;
    Ok(true)
}

/// Adds `name.workspace = true` to the `[dependencies]` of a manifest, if
/// it does not have `name`. Returns whether it changed.
pub fn add_workspace_dependency(manifest_path: &Path, name: &str) -> crate::Result<bool> {
    let mut document = manifest(manifest_path)?;
    let dependencies = document
        .entry("dependencies")
        .or_insert(toml_edit::table())
        .as_table_mut()
        .ok_or("[dependencies] is not a table")?;
    if dependencies.contains_key(name) {
        return Ok(false);
    }
    let mut table = toml_edit::InlineTable::new();
    table.insert("workspace", true.into());
    dependencies.insert(name, toml_edit::value(table));
    std::fs::write(manifest_path, document.to_string())?;
    Ok(true)
}
