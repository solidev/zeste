//! A model's file as `zeste add model` writes it: its doc, the imports its
//! fields need, its struct. The imports: zeste's prelude; zeste's column
//! types and jiff's written by their name (`Interval`, `Date`),
//! through zeste's re-exports, so that the crate needs no dependency of
//! its own; the crate's own types (`AuthorId`, an enum of choices), from
//! `crate`.

use std::path::PathBuf;

use crate::edit;
use crate::templates;

/// The text of `src/<model>.rs`: given `siblings`, the types the crate
/// declares in its other files.
pub(super) fn model_file(
    name: &str,
    table: &str,
    fields: &[(String, String)],
    siblings: &[String],
    bare: bool,
) -> String {
    let mut uses = vec!["use zeste::prelude::*;".to_owned()];
    uses.extend(
        zeste_types(fields)
            .iter()
            // The crate's own type of that name (a model `Date`) wins.
            .filter(|(name, _)| !siblings.iter().any(|ty| ty == name))
            .map(|(_, path)| format!("use {path};")),
    );
    let own = [name.to_owned(), format!("{name}Id")];
    let mut local: Vec<&str> = siblings
        .iter()
        .filter(|ty| !own.contains(ty) && named(fields, ty))
        .map(String::as_str)
        .collect();
    local.sort_unstable();
    local.dedup();
    match local.as_slice() {
        [] => {}
        [one] => uses.push(format!("use crate::{one};")),
        many => uses.push(format!("use crate::{{{}}};", many.join(", "))),
    }
    // In rustfmt's order: `crate` first, then zeste's paths.
    uses.sort();
    format!(
        "//! {name}: the table `{table}`.\n\n{}\n\n{}",
        uses.join("\n"),
        templates::model(name, table, fields, bare)
    )
}

/// The types the crate's files declare (its models, its enums), and the
/// key each model's derive makes beside it (`AuthorId`).
pub(super) fn crate_types(files: &[PathBuf]) -> Vec<String> {
    let mut out = Vec::new();
    for file in files {
        let Ok(source) = std::fs::read_to_string(file) else {
            continue;
        };
        for name in edit::declared_types(&source) {
            if edit::has_model(&source, &name) {
                out.push(format!("{name}Id"));
            }
            out.push(name);
        }
    }
    out
}

/// zeste's column types and jiff's the fields name without a path
/// (`Interval`, `Date`), each with the path it is imported by.
pub(super) fn zeste_types(fields: &[(String, String)]) -> Vec<(&'static str, &'static str)> {
    /// zeste's types a field may name without their path.
    const ZESTE: &[(&str, &str)] = &[
        ("Interval", "zeste::db::types::Interval"),
        ("Date", "zeste::db::jiff::civil::Date"),
        ("DateTime", "zeste::db::jiff::civil::DateTime"),
        ("Time", "zeste::db::jiff::civil::Time"),
        ("Timestamp", "zeste::db::jiff::Timestamp"),
    ];
    ZESTE
        .iter()
        .copied()
        .filter(|(name, _)| named(fields, name))
        .collect()
}

/// Does a field's type name `name` as a word of its own, not after `::`
/// (`jiff::civil::Date`)?
fn named(fields: &[(String, String)], name: &str) -> bool {
    fields.iter().any(|(_, ty)| {
        ty.match_indices(name).any(|(at, _)| {
            let before = &ty[..at];
            let after = &ty[at + name.len()..];
            !before.ends_with("::")
                && !before.ends_with(|c: char| c.is_alphanumeric() || c == '_')
                && !after.starts_with(|c: char| c.is_alphanumeric() || c == '_')
        })
    })
}
