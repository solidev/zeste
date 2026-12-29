//! `zeste messages --library <crate> --lang <code>`: the application's
//! translation of one of its libraries, `locale/<crate>/<code>.po` in the
//! application's crate, written from the library's list of its texts (the
//! catalogue it registered), as Django's `makemessages` writes a
//! project's: a new text with an empty `msgstr`, the translations kept, a
//! text the library lost marked `#~`.

use std::path::Path;

use zeste::query::translate::library::Catalogue;

use super::workspace::Workspace;
use super::{read, update};
use zeste_po::found::Found;

/// The command: the library `name`'s registered list, the application's
/// crate (`[workspace.metadata.zeste] app`), the file written.
pub fn run(
    app: &zeste::Application,
    workspace: &Workspace,
    name: &str,
    code: &str,
) -> Result<(), String> {
    let known = app.translations_known();
    let Some(catalogue) = known.catalogues.iter().find(|c| c.name == name) else {
        let names: Vec<&str> = known.catalogues.iter().map(|c| c.name).collect();
        return Err(format!(
            "messages: the application has no library `{name}` that lists its texts (it has: {})",
            names.join(", ")
        ));
    };
    let app_crate = workspace.app.as_deref().unwrap_or("app");
    let Some(package) = workspace.packages.iter().find(|p| p.name == app_crate) else {
        return Err(format!(
            "messages: no crate `{app_crate}` (the workspace's `app`)"
        ));
    };
    match write(&package.dir, catalogue, code)? {
        Some(line) => println!("{app_crate}: {line}"),
        None => println!("{app_crate}: locale/{name}/{code}.po: unchanged"),
    }
    Ok(())
}

/// The file written when it changed: a line saying so.
pub fn write(app_dir: &Path, catalogue: &Catalogue, code: &str) -> Result<Option<String>, String> {
    let name = format!("locale/{}/{code}.po", catalogue.name);
    let path = app_dir.join(&name);
    let existing = read(&path)?;
    let target = update::Target {
        code,
        master: catalogue.master,
    };
    let (written, changes) = update::update(existing.as_ref(), &texts(catalogue), &target);
    let text = written.write();
    let before = std::fs::read_to_string(&path).ok();
    if before.as_deref() == Some(text.as_str()) {
        return Ok(None);
    }
    std::fs::create_dir_all(path.parent().unwrap_or(app_dir)).map_err(|e| e.to_string())?;
    std::fs::write(&path, &text).map_err(|e| format!("{}: {e}", path.display()))?;
    let what = match before {
        None => "created".to_owned(),
        Some(_) => format!("{} new, {} gone", changes.added, changes.gone),
    };
    Ok(Some(format!("{name}: {what}")))
}

/// The library's texts, as the code's messages are found.
fn texts(catalogue: &Catalogue) -> Vec<Found> {
    catalogue
        .texts
        .iter()
        .map(|text| Found {
            context: text.context.map(str::to_owned),
            id: text.id.to_owned(),
            plural: text.plural.map(str::to_owned),
            is_id: false,
            place: String::new(),
            comments: Vec::new(),
        })
        .collect()
}
