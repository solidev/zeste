//! The foreign tables: the tables of the database a deletion of the
//! models' rows reaches, and that the plan leaves out (`[skip]`).
//!
//! A port of part of a database models some tables; the others are still
//! the old application's, and point to the modelled ones. Deleting a
//! modelled row must still cascade into them, empty their keys, or be
//! refused by them. They are found from the database's keys:
//!
//! 1. every table left out with a key to a table that is deleted from: the
//!    models' tables, at first;
//! 2. a table reached by a key that cascades is deleted from too: the
//!    tables left out that point to it are reached in turn, and so on.
//!
//! The rule of a key is the database's when it has one, else the rules
//! file's ([`super::rules`]), else none (the deletion is refused while
//! such a row points). Written into a crate of their own,
//! `crates/foreign/foreign-tables`, as `Table::foreign(..)`: generated, and
//! rewritten whole by every apply (a table modelled since leaves it).
//!
//! `write_foreign` (called by the apply) finds them (`closure`), writes the
//! crate (`source`, `manifest`: `templates/inspect/foreign-tables.*`) and
//! gives it to the application (`.foreign_tables(..)` in `app()`).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use zeste_db::inspect::Inspected;
use zeste_db::migrations::{State, TableState};

use super::Plan;
use super::rules::Rules;
use crate::Result;
use crate::project::Project;

/// A key of a foreign table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    /// The key's column.
    pub column: String,
    /// The table it points to.
    pub target: String,
    /// The column it points to: the target's key, mostly.
    pub target_column: String,
    /// `cascade`, `set_null`, `restrict`, or `None`.
    pub on_delete: Option<String>,
    /// The column's SQL type (`bigint`, `uuid`).
    pub sql_type: String,
}

/// A foreign table, as `Table::foreign` writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Foreign {
    /// Its name.
    pub table: String,
    /// Its primary key: one column (an integer, a UUID, a text).
    pub key: String,
    /// Its keys to the tables a deletion reaches.
    pub keys: Vec<Key>,
}

/// The foreign tables: written into their crate, which the
/// application depends on and gives (`.foreign_tables(..)`). None, and no
/// crate yet: nothing is written.
pub(super) fn write_foreign(
    project: &Project,
    plan: &Plan,
    inspected: &Inspected,
    have: &BTreeMap<String, PathBuf>,
    rules: Option<&Path>,
) -> Result {
    // Modelled: the plan's tables, and those the project models by hand (a
    // table of `[skip]` with a model of its own). Neither is foreign; both
    // are where deletions start, so the tables pointing at either are
    // found.
    // Not those of another database: the application deletes nothing there.
    let default = |table: &&String| plan.is_default(table);
    if !plan.tables.is_empty() && !plan.tables.keys().any(|table| default(&table)) {
        return Ok(());
    }
    let tables = plan.tables.keys().chain(have.keys());
    let modelled: BTreeSet<String> = tables.filter(default).cloned().collect();
    let (tables, cannot) = closure(&inspected.state, &modelled, &plan.rules);
    for why in &cannot {
        println!("  note: {why}");
    }
    let dir = project.crates.join("foreign").join("foreign-tables");
    if tables.is_empty() && !dir.is_dir() {
        return Ok(());
    }
    let from = match rules {
        Some(rules) => format!(
            "the database's keys and the rules of `{}`",
            rules.file_name().unwrap_or_default().to_string_lossy()
        ),
        None => "the database's keys".to_owned(),
    };
    std::fs::create_dir_all(dir.join("src"))?;
    std::fs::write(dir.join("Cargo.toml"), manifest())?;
    std::fs::write(dir.join("src/lib.rs"), source(&tables, &from))?;
    println!(
        "wrote {} ({} foreign tables)",
        crate::add::shown(&dir.join("src/lib.rs")),
        tables.len()
    );
    let app_dir = project.app_dir()?;
    let path = crate::project::manifest_path(&crate::project::relative(&app_dir, &dir));
    let manifest = app_dir.join("Cargo.toml");
    if crate::edit::add_path_dependency(&manifest, "foreign-tables", &path)? {
        println!("  edited {}", crate::add::shown(&manifest));
    }
    let line = ".foreign_tables(foreign_tables::tables())";
    crate::add::edit_rust(
        &app_dir.join("src/lib.rs"),
        &format!("`{line}` in the chain of `app()`"),
        |source| crate::edit::chain_insert(source, "app", line, &["models"]),
    )
}

/// The closure, from the tables `modelled`; and the tables a deletion
/// reaches that cannot be walked (no primary key of one column), with why.
///
/// Walked until nothing more is reached: a table reached by a key that
/// cascades is deleted from in turn, which reaches the tables pointing to
/// it; a table reached again with more keys is written again.
pub fn closure(
    state: &State,
    modelled: &BTreeSet<String>,
    rules: &Rules,
) -> (Vec<Foreign>, Vec<String>) {
    // The tables rows are deleted from: the models', then what cascades.
    let mut deleted: BTreeSet<String> = modelled.clone();
    let mut reached: BTreeMap<String, Foreign> = BTreeMap::new();
    let mut cannot = Vec::new();
    loop {
        let mut more = false;
        for table in &state.tables {
            if modelled.contains(&table.name) {
                continue;
            }
            let keys = keys_to(table, &deleted, rules);
            if keys.is_empty() || reached.get(&table.name).is_some_and(|f| f.keys == keys) {
                continue;
            }
            let cascades = keys
                .iter()
                .any(|k| k.on_delete.as_deref() == Some("cascade"));
            let Some(key) = single_key(table) else {
                if !cannot.iter().any(|c: &String| c.starts_with(&table.name)) {
                    cannot.push(format!(
                        "{}: no primary key of one column; a deletion that \
                         reaches it is refused by the database",
                        table.name
                    ));
                }
                continue;
            };
            reached.insert(
                table.name.clone(),
                Foreign {
                    table: table.name.clone(),
                    key,
                    keys,
                },
            );
            more = true;
            if cascades {
                deleted.insert(table.name.clone());
            }
        }
        if !more {
            break;
        }
    }
    (reached.into_values().collect(), cannot)
}

/// The keys of `table` to a table rows are `deleted` from, each with its
/// rule: the database's, else the rules file's.
fn keys_to(table: &TableState, deleted: &BTreeSet<String>, rules: &Rules) -> Vec<Key> {
    table
        .columns
        .iter()
        .filter_map(|column| {
            let to = column.references.as_ref()?;
            deleted.contains(&to.table).then(|| Key {
                column: column.name.clone(),
                target: to.table.clone(),
                target_column: to.column.clone(),
                sql_type: column.sql_type.clone(),
                on_delete: to.on_delete.clone().or_else(|| {
                    rules
                        .get(&table.name, &column.name)?
                        .on_delete
                        .map(str::to_owned)
                }),
            })
        })
        .collect()
}

/// The table's primary key, when it is one column (of any type: a
/// deletion's walk casts the keys it carries to it): what the walk reads.
fn single_key(table: &TableState) -> Option<String> {
    let primary: Vec<_> = table.columns.iter().filter(|c| c.primary_key).collect();
    match primary.as_slice() {
        [one] => Some(one.name.clone()),
        _ => None,
    }
}

/// The crate's `lib.rs`.
pub fn source(tables: &[Foreign], from: &str) -> String {
    let mut out = String::new();
    for table in tables {
        let _ = writeln!(
            out,
            "    Table::foreign({:?}, {:?}, &[",
            table.table, table.key
        );
        for key in &table.keys {
            let rule = match key.on_delete.as_deref() {
                Some("cascade") => "Cascade",
                Some("set_null") => "SetNull",
                Some("restrict") => "Restrict",
                _ => "NoAction",
            };
            let mut to = match key.target_column.as_str() {
                "id" => String::new(),
                column => format!(".to({column:?})"),
            };
            if key.sql_type != "bigint" {
                to.push_str(&format!(".of_type({:?})", key.sql_type));
            }
            let _ = writeln!(
                out,
                "        ColumnDef::key({:?}, {:?}, OnDelete::{rule}){to},",
                key.column, key.target
            );
        }
        out.push_str("    ]),\n");
    }
    format!(
        include_str!("../../templates/inspect/foreign-tables.rs"),
        from = from,
        count = tables.len(),
        tables = out
    )
}

/// The crate's `Cargo.toml`.
pub fn manifest() -> String {
    include_str!("../../templates/inspect/foreign-tables.toml").to_owned()
}

#[cfg(test)]
mod tests;
