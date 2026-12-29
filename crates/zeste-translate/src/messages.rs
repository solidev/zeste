//! `zeste messages` (Django's `makemessages`) and `zeste check`'s lines on
//! translations: a plugin the facade installs when the feature
//! `translate` is on ([`Command`]).
//!
//! `zeste messages` reads a crate's Rust files (every target's) and templates
//! (`zeste_po::found`) for `tr!(..)` and `#[msg(..)]`
//! ([`scan`]), and brings each `locale/<code>.po` up to them
//! ([`update`]): a new text with an empty `msgstr`, its places as `#:`, a
//! `// Translators:` comment or a message's doc comment as `#.`; the
//! translations kept; a text the code lost marked `#~`. A file it creates
//! has its language's `Plural-Forms`.

mod args;
mod check;
mod libraries_check;
mod library;
mod pot;
mod update;
mod workspace;

use std::path::Path;

use zeste::api::{CommandError, CommandInput, Plugin, Setup};
use zeste_po::Catalogue;

use workspace::{Package, Workspace};
use zeste_po::found::{self, Found};

/// What `zeste messages` says of itself in `help`.
const ABOUT: &str = "the texts of tr!(..) and #[msg(..)] gathered into each crate's \
locale/<code>.po (Django's makemessages): every crate with a locale/ folder, or -p CRATE \
(repeated) to start one; --check: write nothing, fail when a file is not the code's \
texts (CI); --library CRATE --lang CODE: the application's translation of a \
library (locale/<library>/<code>.po in the application's crate)";

/// The command `messages` and `zeste check`'s lines, as a plugin: the
/// facade installs it when the feature is on.
pub struct Command;

impl Plugin for Command {
    fn install(self, setup: &mut Setup<'_>) {
        setup.command("messages", ABOUT, |input| async move { run(&input) });
        setup.warnings(|app| {
            let mut lines = check::warnings();
            lines.extend(libraries_check::warnings(app));
            lines
        });
    }
}

/// `messages [-p CRATE]…`, or `messages --library CRATE --lang CODE`.
fn run(input: &CommandInput) -> Result<(), CommandError> {
    let args = args::Args::parse(&input.args)?;
    let here = std::env::current_dir().map_err(|e| CommandError::from(e.to_string()))?;
    let workspace = Workspace::find(&here).map_err(CommandError::from)?;
    if let Some((name, code)) = &args.library {
        return library::run(&input.app, &workspace, name, code).map_err(CommandError::from);
    }
    let named = args.crates;
    let chosen: Vec<&Package> = match named.is_empty() {
        true => workspace
            .packages
            .iter()
            .filter(|p| p.dir.join("locale").is_dir())
            .collect(),
        false => named
            .iter()
            .map(|name| {
                workspace
                    .packages
                    .iter()
                    .find(|p| &p.name == name)
                    .ok_or_else(|| {
                        CommandError::from(format!("messages: no crate `{name}` in the workspace"))
                    })
            })
            .collect::<Result<_, _>>()?,
    };
    if chosen.is_empty() {
        return Err(
            "messages: no crate has a locale/ folder: `zeste messages -p CRATE` starts one".into(),
        );
    }
    let mut stale = 0;
    for package in chosen {
        for line in
            write_package(package, &workspace.codes, args.check).map_err(CommandError::from)?
        {
            println!("{line}");
            stale += 1;
        }
    }
    match args.check && stale > 0 {
        true => Err(format!(
            "messages --check: {stale} file(s) are not the code's texts: `zeste messages`"
        )
        .into()),
        false => Ok(()),
    }
}

/// A crate's catalogues written: a line per file that changed.
pub fn write_package(
    package: &Package,
    codes: &[String],
    check: bool,
) -> Result<Vec<String>, String> {
    let found = crate_messages(package);
    let mut lines = Vec::new();
    let mut created = false;
    for code in package.catalogues(codes) {
        let path = package.file(code);
        let existing = read(&path)?;
        let target = update::Target {
            code,
            master: &package.master,
        };
        let has_ids = found.iter().any(|f| f.is_id);
        if existing.is_none() && code == package.master && !has_ids {
            continue;
        }
        let (catalogue, changes) = update::update(existing.as_ref(), &found, &target);
        let text = catalogue.write();
        let before = std::fs::read_to_string(&path).ok();
        if before.as_deref() == Some(text.as_str()) {
            continue;
        }
        if check {
            lines.push(format!(
                "{}: locale/{code}.po: not the code's texts",
                package.name
            ));
            continue;
        }
        std::fs::create_dir_all(package.dir.join("locale")).map_err(|e| e.to_string())?;
        std::fs::write(&path, &text).map_err(|e| format!("{}: {e}", path.display()))?;
        created |= before.is_none();
        let what = match before {
            None => "created".to_owned(),
            Some(_) => format!("{} new, {} gone", changes.added, changes.gone),
        };
        lines.push(format!("{}: locale/{code}.po: {what}", package.name));
    }
    if package.library {
        lines.extend(pot::write(package, check)?);
    }
    if created {
        touch_crate_root(&package.dir);
    }
    Ok(lines)
}

/// The messages of a crate: every target's sources, then its templates.
pub fn crate_messages(package: &Package) -> Vec<Found> {
    found::messages(&package.dir, &package.sources)
}

/// A catalogue read; `None` when the file does not exist.
pub fn read(path: &Path) -> Result<Option<Catalogue>, String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Ok(None);
    };
    Catalogue::parse(&text)
        .map(Some)
        .map_err(|e| format!("{}, {e}", path.display()))
}

/// The crate's root file touched: a catalogue created is not yet tracked
/// by the crate's build (`tr!` tracks the files it found), so the next
/// `cargo build` would not read it.
fn touch_crate_root(dir: &Path) {
    for root in ["src/lib.rs", "src/main.rs"] {
        if let Ok(file) = std::fs::File::options().append(true).open(dir.join(root)) {
            let _ = file.set_modified(std::time::SystemTime::now());
        }
    }
}

#[cfg(test)]
mod tests;
