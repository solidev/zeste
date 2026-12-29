//! What `zeste check` asks of the migrations without a database: names that
//! clash, models changed without a migration, a binary built without
//! [`make`](super::make) having run.

use std::collections::BTreeMap;

use super::diff::{Ask, NoRename, Operation, diff};
use super::state::State;
use super::{Domain, failed, recorded_state};
use crate::Error;

/// Two constraints of a table, or two indexes anywhere, under one name:
/// the database would refuse the second.
pub fn clashes(domains: &[Domain]) -> Vec<String> {
    let states = State::of_domains(domains);
    let mut seen: BTreeMap<&str, &str> = BTreeMap::new();
    let mut out = Vec::new();
    for (table, name) in states.iter().flat_map(State::names) {
        if let Some(other) = seen.insert(name, table) {
            out.push(match other == table {
                true => format!("{table} has two constraints or indexes named `{name}`"),
                false => format!("{other} and {table} both have a `{name}`"),
            });
        }
    }
    out.extend(domains.iter().flat_map(uncreated_functions));
    out.extend(enum_types_twice(domains));
    // A domain's migrations are applied to one database.
    for domain in domains {
        let mut databases: Vec<&str> = domain.tables.iter().map(|t| t.database).collect();
        databases.sort_unstable();
        databases.dedup();
        if databases.len() > 1 {
            out.push(format!(
                "the domain {} has models in several databases ({}): its migrations are \
                 applied to one; put each database's models in a domain of their own",
                domain.name,
                databases.join(", ")
            ));
        }
    }
    out
}

/// Two Rust enums naming one enumerated type with other labels: the
/// database has one list.
fn enum_types_twice(domains: &[Domain]) -> Vec<String> {
    let mut seen: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut out = Vec::new();
    let columns = domains
        .iter()
        .flat_map(|d| d.tables.iter())
        .flat_map(|t| t.columns.iter().map(move |c| (t.name, c)));
    for (table, column) in columns {
        let (Some(name), Some(choices)) = (column.enum_type, column.choices) else {
            continue;
        };
        let labels: Vec<&str> = choices.values.iter().map(|(v, _)| *v).collect();
        match seen.get(name) {
            Some(other) if *other != labels => out.push(format!(
                "the enumerated type {name} is given two lists of labels ({} and, by \
                 {table}.{}, {}): one Rust enum per type",
                other.join(", "),
                column.name,
                labels.join(", ")
            )),
            Some(_) => {}
            None => {
                seen.insert(name, labels);
            }
        }
    }
    out
}

/// The functions of a domain (`.function(..)`, `.object("FUNCTION", ..)`)
/// whose SQL does not create a function of their name: a declaration
/// and its SQL that do not go together.
fn uncreated_functions(domain: &Domain) -> Vec<String> {
    domain
        .objects
        .iter()
        .filter(|object| object.kind == "FUNCTION")
        .filter_map(|object| {
            let name = object.name.split('(').next().unwrap_or(&object.name);
            let sql = object.sql.to_lowercase();
            let creates =
                sql.contains("function") && sql.contains(&format!("{}(", name.to_lowercase()));
            (!creates).then(|| {
                format!(
                    "the domain {}'s function `{}`: its SQL does not create a function `{name}`",
                    domain.name, object.name
                )
            })
        })
        .collect()
}

/// What the binary's models have that its own migrations have not: the
/// binary was built without [`make`](super::make) having been run.
pub fn unmigrated(domains: &[Domain]) -> Result<Vec<String>, Error> {
    let mut out = Vec::new();
    for (domain, now) in domains.iter().zip(State::of_domains(domains)) {
        let Some((_, state)) = domain.embedded else {
            continue;
        };
        let before: State = match state {
            "" => State::default(),
            state => serde_json::from_str(state)
                .map_err(|e| failed(format!("the recorded state of {}: {e}", domain.name)))?,
        };
        if !diff(&before, &now, &mut NoRename).is_empty() {
            out.push(domain.name.clone());
        }
    }
    Ok(out)
}

/// What each domain's models have that its migrations have not: nothing,
/// when every change of the models has its migration.
pub fn pending_changes(
    domains: &[Domain],
    ask: &mut dyn Ask,
) -> Result<Vec<(String, Vec<Operation>)>, Error> {
    let mut out = Vec::new();
    for (domain, now) in domains.iter().zip(State::of_domains(domains)) {
        let before = recorded_state(domain)?;
        let ops = diff(&before, &now, ask);
        if !ops.is_empty() {
            out.push((domain.name.clone(), ops));
        }
    }
    Ok(out)
}
