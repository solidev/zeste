//! A key's `#[fk(…)]`: to a model of the same crate, by its model and
//! with the relation it carries and the one it gives back (`reverse =`,
//! named as Django names it); else by its table (`external`, `unfollowed`);
//! then its rule on deletion (the database's, or the rules file's
//! `in_code`), its constraint and index.

use std::collections::BTreeSet;

use zeste_db::migrations::{ColumnState, State, TableState};

use crate::inspect::Plan;
use crate::inspect::names::{field, prefix};
use crate::inspect::types::key_of;

/// Names a model's relations cannot take: what the derive gives every
/// model and path.
const TAKEN: &[&str] = &["count", "rows", "filter", "query", "objects", "all", "root"];

#[allow(clippy::too_many_arguments)]
pub(super) fn fk_args(
    plan: &Plan,
    state: &State,
    table: &TableState,
    column: &ColumnState,
    references: &zeste_db::migrations::ReferenceState,
    domain: &str,
    column_names: &BTreeSet<&str>,
) -> String {
    let target = &references.table;
    let mut parts = Vec::new();
    let same_domain = plan.tables.contains_key(target) && plan.domain_of(target) == domain;
    // A key to a model of the same crate carries a relation, named as the
    // column without `_id`, when that name is free.
    let relation = column.name.strip_suffix("_id").filter(|stem| {
        !stem.is_empty()
            && field(stem).is_ok_and(|f| !f.starts_with("r#"))
            && !column_names.contains(stem)
            && !TAKEN.contains(stem)
    });
    match (same_domain, relation) {
        // A key by model points to the target's primary key.
        (true, Some(_)) if key_of(state, target) == Some(references.column.as_str()) => {
            parts.push(plan.tables[target].model.clone());
            if let Some(name) = reverse_name(state, table, column, target) {
                parts.push(format!("reverse = {name}"));
            }
        }
        _ => {}
    }
    if parts.is_empty() {
        parts.push(format!("table = {target:?}"));
        if references.column != "id" {
            parts.push(format!("key = {:?}", references.column));
        }
        match plan.tables.contains_key(target) {
            false => parts.push("external".to_owned()),
            // A key to another domain: its relation is declared where
            // both models are seen (`zeste::relations!`), by hand, when
            // the code follows it.
            true => parts.push("unfollowed".to_owned()),
        }
    }
    if let Some(action) = &references.on_delete {
        parts.push(format!("on_delete = {action}"));
    } else if let Some(rule) = plan.rules.in_code(&table.name, &column.name, None) {
        // The old application's rule (the rules file), not the database's:
        // zeste's deletion does it, the key stays as it is.
        parts.push(format!("on_delete = {rule}"));
        parts.push("in_code".to_owned());
    }
    parts.push(format!("constraint = {:?}", references.name));
    if references.unindexed {
        parts.push("unindexed".to_owned());
    } else {
        parts.push(format!("index = {:?}", references.index));
    }
    if references.deferred {
        parts.push("deferred".to_owned());
    }
    parts.join(", ")
}

/// The relation a key gives its target back, as Django names it when the
/// model says nothing: `<model>_set` (`usergrouplink_set`), or, when the
/// table has several keys to the target, `<model>_<key>_set`
/// (`distance_location_a_set`). `None` when that name is a column of the
/// target, or one the derive takes.
fn reverse_name(
    state: &State,
    table: &TableState,
    column: &ColumnState,
    target: &str,
) -> Option<String> {
    let (_, model) = prefix(&table.name);
    let stem = column.name.strip_suffix("_id").unwrap_or(&column.name);
    let to_target = table
        .columns
        .iter()
        .filter(|c| c.references.as_ref().is_some_and(|r| r.table == target))
        .count();
    let name = match to_target {
        1 => format!("{model}_set"),
        _ => format!("{model}_{stem}_set"),
    };
    let taken = state
        .table(target)
        .is_some_and(|t| t.columns.iter().any(|c| c.name == name))
        || TAKEN.contains(&name.as_str());
    (field(&name).is_ok_and(|f| !f.starts_with("r#")) && !taken).then_some(name)
}
