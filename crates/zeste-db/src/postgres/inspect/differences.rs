//! [`differences`]: two [`State`]s compared, the differences said as
//! sentences. What `zeste inspect` and the tests use to tell a database
//! from the one its migrations build.

use std::collections::BTreeSet;

use crate::postgres::migrations::{CheckState, IndexState, State, TableState};

/// The differences between two states, as sentences; none when they are
/// the same. `exact` compares the text of defaults, conditions and indexes
/// written by hand; without it only that they are there (a model writes
/// `'open'` where the database says `'open'::character varying`).
pub fn differences(a: &State, b: &State, exact: bool) -> Vec<String> {
    let mut out = Vec::new();
    if exact {
        extensions_and_objects(a, b, &mut out);
    }
    for table in &a.tables {
        let Some(other) = b.table(&table.name) else {
            out.push(format!("{}: only in the first", table.name));
            continue;
        };
        columns(table, other, exact, &mut out);
        uniques(table, other, &mut out);
        indexes(table, other, exact, &mut out);
        checks(table, other, exact, &mut out);
    }
    for table in &b.tables {
        if a.table(&table.name).is_none() {
            out.push(format!("{}: only in the second", table.name));
        }
    }
    out
}

/// The extensions and the objects (types, configurations, functions) of
/// one state and not the other, or different.
fn extensions_and_objects(a: &State, b: &State, out: &mut Vec<String>) {
    let (ea, eb): (BTreeSet<_>, BTreeSet<_>) =
        (a.extensions.iter().collect(), b.extensions.iter().collect());
    for missing in ea.difference(&eb) {
        out.push(format!("extension {missing}: only in the first"));
    }
    for missing in eb.difference(&ea) {
        out.push(format!("extension {missing}: only in the second"));
    }
    for object in &a.objects {
        match b.objects.iter().find(|o| o.name == object.name) {
            None => out.push(format!(
                "{} {}: only in the first",
                object.kind, object.name
            )),
            Some(other) if other != object => out.push(format!(
                "{} {}: {:?} and {:?}",
                object.kind, object.name, object.sql, other.sql
            )),
            Some(_) => {}
        }
    }
    for object in &b.objects {
        if !a.objects.iter().any(|o| o.name == object.name) {
            out.push(format!(
                "{} {}: only in the second",
                object.kind, object.name
            ));
        }
    }
    for e in &a.enums {
        match b.enums.iter().find(|o| o.name == e.name) {
            None => out.push(format!("TYPE {}: only in the first", e.name)),
            Some(other) if other.labels != e.labels => out.push(format!(
                "TYPE {}: labels {} and {}",
                e.name,
                e.labels.join(", "),
                other.labels.join(", ")
            )),
            Some(_) => {}
        }
    }
    for e in &b.enums {
        if !a.enums.iter().any(|o| o.name == e.name) {
            out.push(format!("TYPE {}: only in the second", e.name));
        }
    }
}

/// The columns of a table in both: their names in order, then each
/// column's definition (without `exact`, a default or a generation only
/// there or not).
fn columns(table: &TableState, other: &TableState, exact: bool, out: &mut Vec<String>) {
    let name = &table.name;
    let names = |t: &TableState| t.columns.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
    if names(table) != names(other) {
        out.push(format!(
            "{name}: columns {:?} and {:?}",
            names(table),
            names(other)
        ));
    }
    for column in &table.columns {
        let Some(theirs) = other.column(&column.name) else {
            continue;
        };
        let (mut mine, mut theirs) = (column.clone(), theirs.clone());
        if !exact {
            for c in [&mut mine, &mut theirs] {
                c.default = c.default.as_ref().map(|_| String::new());
                c.generated = c.generated.as_ref().map(|_| String::new());
            }
        }
        if mine != theirs {
            out.push(format!("{name}.{}: {mine:?} and {theirs:?}", column.name));
        }
    }
}

/// The uniques of a table in both, by name.
fn uniques(table: &TableState, other: &TableState, out: &mut Vec<String>) {
    let mut uniques = (table.uniques.clone(), other.uniques.clone());
    uniques.0.sort_by(|x, y| x.name.cmp(&y.name));
    uniques.1.sort_by(|x, y| x.name.cmp(&y.name));
    if uniques.0 != uniques.1 {
        out.push(format!(
            "{}: uniques {:?} and {:?}",
            table.name, uniques.0, uniques.1
        ));
    }
}

/// The indexes of a table in both, by name; without `exact`, an index
/// written by hand, a partial or a unique one is only there or not: the
/// database reads a unique index on columns, partial or not, as columns
/// (`#[unique(on(..), where = "…", index)]`), which a model may write by
/// hand (`#[index(unique, sql = "(a, b) WHERE …")]`).
fn indexes(table: &TableState, other: &TableState, exact: bool, out: &mut Vec<String>) {
    let loose_index =
        |i: &IndexState| match exact || (i.sql.is_none() && i.condition.is_none() && !i.unique) {
            true => i.clone(),
            false => IndexState {
                columns: Vec::new(),
                sql: Some(String::new()),
                condition: None,
                ..i.clone()
            },
        };
    let mut indexes: (Vec<_>, Vec<_>) = (
        table.indexes.iter().map(loose_index).collect(),
        other.indexes.iter().map(loose_index).collect(),
    );
    indexes.0.sort_by(|x, y| x.name.cmp(&y.name));
    indexes.1.sort_by(|x, y| x.name.cmp(&y.name));
    if indexes.0 != indexes.1 {
        out.push(format!(
            "{}: indexes {:?} and {:?}",
            table.name, indexes.0, indexes.1
        ));
    }
}

/// The conditions of a table in both, by name; without `exact`, only
/// their names.
fn checks(table: &TableState, other: &TableState, exact: bool, out: &mut Vec<String>) {
    let loose_check = |c: &CheckState| CheckState {
        sql: match exact {
            true => c.sql.clone(),
            false => String::new(),
        },
        ..c.clone()
    };
    let mut checks: (Vec<_>, Vec<_>) = (
        table.checks.iter().map(loose_check).collect(),
        other.checks.iter().map(loose_check).collect(),
    );
    checks.0.sort_by(|x, y| x.name.cmp(&y.name));
    checks.1.sort_by(|x, y| x.name.cmp(&y.name));
    if checks.0 != checks.1 {
        out.push(format!(
            "{}: conditions {:?} and {:?}",
            table.name, checks.0, checks.1
        ));
    }
}
