//! A resource's serializers, from its table: what goes out (every column)
//! and what can be written (every column the database does not compute),
//! generated from the model's columns (`#[zeste::serializer]`,
//! `#[zeste::input]`), keys under their columns' names; a text kept as the
//! database holds it (`allow_blank, keep_spaces`), a typed key
//! (`types::key_type`) not being one; a binary column (`Bytes`) named,
//! since an input from the model leaves it out unless named (Django's
//! `BinaryField` is not editable).
//!
//! The input does not check that a key's target exists (`fk = false`):
//! inspect's round trip (`app/tests/api.rs`) writes rows whose targets it
//! did not copy. Its comment says so, and how to turn the checks on.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use zeste_db::migrations::{ColumnState, State, TableState};

use crate::Result;
use crate::inspect::Plan;
use crate::inspect::names::field;
use crate::inspect::types::{KeyType, RustType, key_type, rust_type};

/// What goes out (every column) and what is written (every column the
/// database does not compute), generated from the model's columns; a text
/// written as the database holds it.
pub(super) fn serializers(
    table: &TableState,
    model: &str,
    models: &str,
    enums: &BTreeSet<String>,
    // The plan and what it reads, to tell the typed keys from texts.
    keys: Option<(&Plan, &State, &BTreeMap<String, std::path::PathBuf>)>,
) -> Result<String> {
    // The fields the input names: a text with its options, or a binary
    // column, which `fields = all` leaves out.
    let mut named = Vec::new();
    let mut key = None;
    for column in &table.columns {
        let rust = rust_type(&column.sql_type, enums)
            .ok_or_else(|| format!("{}.{}: unknown type", table.name, column.name))?;
        if column.primary_key {
            key.get_or_insert(field(&column.name)?);
        }
        let typed = keys
            .and_then(|(plan, state, have)| key_type(plan, state, table, column, &rust.ty, have));
        if is_text(column, &rust, typed.as_ref()) {
            let text = field(&column.name)?;
            named.push(format!(
                "    #[input(allow_blank, keep_spaces)]\n    pub {text}: _,"
            ));
        } else if rust.ty == "Bytes" && !is_computed(column) {
            let binary = field(&column.name)?;
            named.push(format!(
                "    /// Binary: named, or an input from the model leaves it out.\n    \
                 pub {binary}: _,"
            ));
        }
    }
    let mandatory = key.map(|k| format!(", mandatory({k})")).unwrap_or_default();
    let mut out = format!(
        "//! {model}: what goes out, what can be written.\n\n\
         use {models}::{model};\n\n\
         /// Every column, keys under their columns' names.\n\
         #[zeste::serializer(model = {model}, fields = all{mandatory}, keys = columns)]\n\
         pub struct {model}Out;\n\n\
         /// Every column the database does not compute; a text written as the\n\
         /// database holds it, blank and with its spaces (as Django keeps it).\n\
         ///\n\
         /// Keys are not checked by this input (`fk = false`): the round trip of\n\
         /// `tests/api.rs` writes rows whose targets it did not copy. Remove it to\n\
         /// answer a missing key with DRF's sentence rather than the database's.\n\
         #[zeste::input(model = {model}, fields = all, keys = columns, fk = false)]\n\
         pub struct {model}In"
    );
    match named.as_slice() {
        [] => out.push_str(";\n"),
        _ => {
            out.push_str(" {\n");
            for field in &named {
                let _ = writeln!(out, "{field}");
            }
            out.push_str("}\n");
        }
    }
    Ok(out)
}

/// A text column the input writes: not a typed key (what it holds is
/// checked as a key), not computed by the database.
fn is_text(column: &ColumnState, rust: &RustType, typed: Option<&KeyType>) -> bool {
    rust.ty == "String" && typed.is_none() && !is_computed(column)
}

/// A column the database computes: generated, or a key it numbers.
fn is_computed(column: &ColumnState) -> bool {
    column.generated.is_some() || (column.primary_key && !column.manual_key)
}
