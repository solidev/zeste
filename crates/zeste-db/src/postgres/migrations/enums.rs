//! The PostgreSQL enumerated types of a domain (`#[derive(EnumType)]`):
//! recorded by their labels, not as opaque SQL, so that a change is an
//! `ALTER TYPE` and never the drop of a type that columns use.
//!
//! What PostgreSQL allows, and what each change costs (verified on
//! PostgreSQL 18):
//!
//! - a label added (`ADD VALUE`): instant; but it cannot be used in the
//!   transaction that added it, so `make` writes such additions in a
//!   migration of their own, before the rest;
//! - a label renamed (`RENAME VALUE`): instant, the rows follow;
//! - a label removed, or the order changed: a new type, every column
//!   converted (the table rewritten under an exclusive lock), the old type
//!   dropped; it fails, whole, if a row holds a label removed. Written,
//!   marked to complete: someone reads it first.
//!
//! [`of_tables`] reads the types of a domain's columns; [`assign`] gives
//! each to the first domain that uses it; [`changes`] compares two lists;
//! the SQL is in `enums/sql.rs`.

pub(super) mod sql;

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use zeste_query::Table;

use super::diff::{Ask, Operation};
use super::state::State;

/// An enumerated type as a migration records it: its labels, in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnumState {
    /// The type's name (`record_status`).
    pub name: String,
    /// Its labels, in their order.
    pub labels: Vec<String>,
}

/// A column of an enumerated type, as a replacement of the type converts
/// it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumColumn {
    /// Its table.
    pub table: String,
    /// The column.
    pub column: String,
    /// An array of the type.
    pub array: bool,
    /// Its default, set again once converted.
    pub default: Option<String>,
}

/// Where a label added goes among the others.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LabelPlace {
    /// After this label.
    After(String),
    /// Before this one (a label added first).
    Before(String),
}

/// The enumerated types of the columns of `tables`, in the order they are
/// met, each once.
pub fn of_tables(tables: &[Table]) -> Vec<EnumState> {
    let mut out: Vec<EnumState> = Vec::new();
    for column in tables.iter().flat_map(|t| t.columns.iter()) {
        let (Some(name), Some(choices)) = (column.enum_type, column.choices) else {
            continue;
        };
        if !out.iter().any(|e| e.name == name) {
            out.push(EnumState {
                name: name.to_owned(),
                labels: choices
                    .values
                    .iter()
                    .map(|(v, _)| (*v).to_owned())
                    .collect(),
            });
        }
    }
    out
}

/// Each type to the first domain (in the order given: the application's,
/// which respects what each needs) whose models use it: the others use
/// it, and do not create it.
pub fn assign(states: &mut [State]) {
    let mut taken: BTreeSet<String> = BTreeSet::new();
    for state in states {
        state.enums.retain(|e| taken.insert(e.name.clone()));
    }
}

/// The columns of `before`'s tables whose type is `name`, or an array of
/// it; each with its default as `after` has it (the old one may be a label
/// removed).
fn columns_of(before: &State, after: &State, name: &str) -> Vec<EnumColumn> {
    let array = format!("{name}[]");
    let mut out = Vec::new();
    for table in &before.tables {
        for column in &table.columns {
            if column.sql_type == name || column.sql_type == array {
                let now = after
                    .table(&table.name)
                    .and_then(|t| t.column(&column.name));
                out.push(EnumColumn {
                    table: table.name.clone(),
                    column: column.name.clone(),
                    array: column.sql_type == array,
                    default: now.and_then(|c| c.default.clone()),
                });
            }
        }
    }
    out
}

/// What changes the types of `before` into those of `after`: the first
/// operations of a migration (types created, labels renamed or added,
/// types replaced), and those that come last (types gone, once no
/// column uses them).
pub fn changes(
    before: &State,
    after: &State,
    ask: &mut dyn Ask,
) -> (Vec<Operation>, Vec<Operation>) {
    let (mut first, mut last) = (Vec::new(), Vec::new());
    for gone in before
        .enums
        .iter()
        .filter(|e| !after.enums.iter().any(|a| a.name == e.name))
    {
        last.push(Operation::DropEnum(gone.name.clone()));
    }
    for now in &after.enums {
        match before.enums.iter().find(|e| e.name == now.name) {
            None => first.push(Operation::CreateEnum(now.clone())),
            Some(was) if was.labels == now.labels => {}
            Some(was) => first.extend(changed((before, after), was, now, ask)),
        }
    }
    (first, last)
}

/// One type whose labels changed: renames (asked), then additions in
/// place, or a replacement when a label is gone or the order changed.
fn changed(
    (before, after): (&State, &State),
    was: &EnumState,
    now: &EnumState,
    ask: &mut dyn Ask,
) -> Vec<Operation> {
    let name = &now.name;
    let mut ops = Vec::new();
    let mut labels = was.labels.clone();
    let mut added: Vec<&String> = now
        .labels
        .iter()
        .filter(|l| !was.labels.contains(l))
        .collect();
    for old in was.labels.iter().filter(|l| !now.labels.contains(l)) {
        if let Some(at) = added
            .iter()
            .position(|new| ask.renamed_value(name, old, new))
        {
            let new = added.remove(at);
            ops.push(Operation::RenameEnumValue {
                name: name.clone(),
                from: old.clone(),
                to: new.clone(),
            });
            for label in labels.iter_mut().filter(|l| *l == old) {
                label.clone_from(new);
            }
        }
    }
    let kept: Vec<&String> = now.labels.iter().filter(|l| labels.contains(l)).collect();
    let in_order = labels.len() == kept.len() && labels.iter().zip(&kept).all(|(a, b)| a == *b);
    if !in_order {
        ops.push(Operation::ReplaceEnum {
            name: name.clone(),
            labels: now.labels.clone(),
            removed: labels
                .into_iter()
                .filter(|l| !now.labels.contains(l))
                .collect(),
            columns: columns_of(before, after, name),
        });
        return ops;
    }
    for (at, label) in now.labels.iter().enumerate() {
        if !added.contains(&label) {
            continue;
        }
        let place = match at {
            0 => LabelPlace::Before(kept.first().map_or_else(String::new, |l| (*l).clone())),
            _ => LabelPlace::After(now.labels[at - 1].clone()),
        };
        ops.push(Operation::AddEnumValue {
            name: name.clone(),
            value: label.clone(),
            place,
        });
    }
    ops
}

#[cfg(test)]
mod tests;
