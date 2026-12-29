//! Writing a library's list of its texts, `locale/<crate>.pot`
//! (`zeste_po::found::pot`): made of its usual targets' sources, as its
//! generated test reads them.

use zeste_po::found;

use super::workspace::Package;

/// The list's text for the crate.
pub fn text(package: &Package) -> String {
    let sources = found::usual_sources(&package.dir);
    found::pot(&found::messages(&package.dir, &sources))
}

/// Writes the crate's list when it changed (or, `check`, only says so): a
/// line saying so.
pub fn write(package: &Package, check: bool) -> Result<Option<String>, String> {
    let name = format!("locale/{}.pot", package.name);
    let path = package.dir.join(&name);
    let text = text(package);
    if std::fs::read_to_string(&path).ok().as_deref() == Some(text.as_str()) {
        return Ok(None);
    }
    if check {
        return Ok(Some(format!(
            "{}: {name}: not the code's texts",
            package.name
        )));
    }
    std::fs::create_dir_all(package.dir.join("locale")).map_err(|e| e.to_string())?;
    std::fs::write(&path, &text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some(format!("{}: {name}: written", package.name)))
}
