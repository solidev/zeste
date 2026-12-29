//! A domain's `lib.rs`: written whole for a new models crate (its modules,
//! re-exports, `schema()` and `migrations()`: `lib_source`), or given the
//! new models in one written before (`extend_lib`), what it cannot place
//! said to add by hand.

use std::fmt::Write as _;
use std::path::Path;

use crate::Result;
use crate::edit::{after_last as insert_after_last, below_doc};

/// A domain's `lib.rs`, written before, given the new models: their
/// modules, their re-exports, their tables in `schema()`. What cannot be
/// placed is said, to add by hand.
pub(super) fn extend_lib(lib: &Path, modules: &[(String, String)]) -> Result {
    let mut source = std::fs::read_to_string(lib)?;
    let mut by_hand = Vec::new();
    for (module, model) in modules {
        // A crate `zeste add domain` wrote has no module yet: the first
        // goes below the crate's doc, its re-export below the modules.
        let line = format!("mod {module};");
        match insert_after_last(&source, "mod ", &line).or_else(|| below_doc(&source, &line)) {
            Some(out) => source = out,
            None => by_hand.push(line),
        }
        let line = format!("pub use {module}::*;");
        match insert_after_last(&source, "pub use ", &line)
            .or_else(|| insert_after_last(&source, "mod ", &line))
        {
            Some(out) => source = out,
            None => by_hand.push(line),
        }
        let item = format!("Table::of::<{model}>()");
        match crate::edit::vec_insert(&source, "schema", &item) {
            Ok(out) => source = out,
            Err(why) => by_hand.push(format!("`{item},` in `schema()` ({why})")),
        }
    }
    std::fs::write(lib, &source)?;
    println!("  edited {}", lib.display());
    for line in by_hand {
        println!("  NOT edited {}: add by hand {line}", lib.display());
    }
    Ok(())
}

/// A domain's `lib.rs` given its `enums.rs`: the module, and its
/// re-export.
pub(super) fn extend_lib_with_enums(lib: &Path) -> Result {
    let mut source = std::fs::read_to_string(lib)?;
    for (line, after) in [("mod enums;", "mod "), ("pub use enums::*;", "pub use ")] {
        match insert_after_last(&source, after, line).or_else(|| below_doc(&source, line)) {
            Some(out) => source = out,
            None => println!("  NOT edited {}: add by hand {line}", lib.display()),
        }
    }
    std::fs::write(lib, &source)?;
    Ok(())
}

/// A new models crate's `lib.rs` (`templates/inspect/models-lib.rs`): its
/// modules and their re-exports, `schema()` listing its models, and
/// `migrations()` with the extensions and the objects its first migration
/// creates.
pub(super) fn lib_source(
    domain: &str,
    modules: &[(String, String)],
    extensions: &[&String],
    objects: &[(&zeste_db::migrations::ObjectState, String)],
) -> String {
    let (mut mods, mut uses, mut tables, mut calls) =
        (String::new(), String::new(), String::new(), String::new());
    for (module, model) in modules {
        let _ = writeln!(mods, "mod {module};");
        // Everything a model's module gives: the model, its column enum
        // (`LocationColumn`), its relations' hops (`GEOREGION_DEPARTEMENTS`)
        // and the traits of the relations it gives back to other models.
        let _ = writeln!(uses, "pub use {module}::*;");
        let _ = writeln!(tables, "        Table::of::<{model}>(),");
    }
    for extension in extensions {
        let _ = write!(calls, "\n        .extension({extension:?})");
    }
    for (object, file) in objects {
        let _ = write!(
            calls,
            "\n        .object({:?}, {:?}, include_str!(\"../sql/{file}\"))",
            object.kind, object.name
        );
    }
    format!(
        include_str!("../../templates/inspect/models-lib.rs"),
        domain = domain,
        modules = mods,
        uses = uses,
        tables = tables,
        calls = calls
    )
}

#[cfg(test)]
mod tests;
