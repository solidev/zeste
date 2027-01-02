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

/// Turns a feature of a dependency of `[workspace.dependencies]` on. One
/// written as its version alone (`zeste = "0.0.1"`, what `zeste new`
/// writes) becomes a table with that version.
pub fn add_workspace_feature(manifest_path: &Path, name: &str, feature: &str) -> crate::Result {
    let mut document = manifest(manifest_path)?;
    let dependency = document
        .get_mut("workspace")
        .and_then(|workspace| workspace.get_mut("dependencies"))
        .and_then(|dependencies| dependencies.get_mut(name))
        .ok_or_else(|| format!("[workspace.dependencies] has no {name}"))?;
    if let Some(version) = dependency.as_str().map(str::to_owned) {
        let mut table = toml_edit::InlineTable::new();
        table.insert("version", version.into());
        *dependency = toml_edit::value(table);
    }
    let table = dependency
        .as_table_like_mut()
        .ok_or_else(|| format!("[workspace.dependencies] {name} is not a dependency"))?;
    let mut features = match table.get("features").and_then(|f| f.as_array()) {
        Some(features) => features.clone(),
        None => toml_edit::Array::new(),
    };
    if !features.iter().any(|f| f.as_str() == Some(feature)) {
        features.push(feature);
    }
    table.insert("features", toml_edit::value(features));
    std::fs::write(manifest_path, document.to_string())?;
    Ok(())
}

/// The version and the features of the crates `zeste` itself has a layer
/// depend on.
const KNOWN: &[(&str, &str)] = &[
    ("serde", "{ version = \"1\", features = [\"derive\"] }"),
    ("serde_json", "\"1\""),
];

/// Adds `name` to `[workspace.dependencies]`, for the first crate that
/// asks for it (`name.workspace = true`): cargo warns of one no crate
/// uses, so a new project has none. Returns whether it changed.
pub fn share_dependency(workspace: &Path, name: &str) -> crate::Result<bool> {
    let Some((_, line)) = KNOWN.iter().find(|(known, _)| *known == name) else {
        return Ok(false);
    };
    let mut document = manifest(workspace)?;
    let dependencies = document
        .get_mut("workspace")
        .and_then(|workspace| workspace.get_mut("dependencies"))
        .and_then(|dependencies| dependencies.as_table_mut())
        .ok_or("[workspace.dependencies] is not a table")?;
    if dependencies.contains_key(name) {
        return Ok(false);
    }
    let value: toml_edit::Value = line.parse().map_err(|e| format!("{name}: {e}"))?;
    dependencies.insert(name, toml_edit::value(value));
    std::fs::write(workspace, document.to_string())?;
    Ok(true)
}

#[cfg(test)]
mod tests;
