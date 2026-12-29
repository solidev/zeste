//! From one state to the next: the operations that turn a domain's schema
//! into what its models now describe, and their SQL.
//!
//! [`diff`] is here, with what it does for the objects, the tables gone,
//! new or renamed; a table kept is compared in `kept.rs`. [`Operation`] is
//! in `operation.rs`, its SQL in `sql.rs`, and [`Ask`], what is asked about
//! renames, in `ask.rs`.
//!
//! The operations are found in an order that is not the one they can run
//! in: a key may point to a table created later, a column dropped may
//! still be read by a key. `Plan` keeps them in four lists, put in order
//! at the end.

mod ask;
mod constraints;
mod kept;
mod operation;
mod sql;

pub use ask::{Ask, NoRename, Renames};
pub use operation::Operation;
pub use sql::TO_COMPLETE;

use super::state::{ColumnState, ObjectState, State, TableState};

/// The same columns, whatever the table is called: what a renamed table
/// looks like.
fn same_shape(a: &TableState, b: &TableState) -> bool {
    a.columns.len() == b.columns.len()
        && a.columns.iter().zip(&b.columns).all(|(a, b)| {
            a.name == b.name
                && a.sql_type == b.sql_type
                && a.nullable == b.nullable
                && a.primary_key == b.primary_key
                && a.unique.is_some() == b.unique.is_some()
                && a.default == b.default
                && match (&a.references, &b.references) {
                    (Some(a), Some(b)) => a.same_target(b),
                    (None, None) => true,
                    _ => false,
                }
        })
}

/// What a new table has beyond its columns and keys.
fn extras(table: &TableState, ops: &mut Vec<Operation>) {
    let name = &table.name;
    ops.extend(table.uniques.iter().map(|unique| Operation::AddUnique {
        table: name.clone(),
        unique: unique.clone(),
    }));
    ops.extend(table.indexes.iter().map(|index| Operation::CreateIndex {
        table: name.clone(),
        index: index.clone(),
    }));
    ops.extend(table.checks.iter().map(|check| Operation::AddCheck {
        table: name.clone(),
        check: check.clone(),
    }));
}

/// The same column, whatever it is called.
fn same_but_name(a: &ColumnState, b: &ColumnState) -> bool {
    a.sql_type == b.sql_type
        && a.nullable == b.nullable
        && a.references.is_some() == b.references.is_some()
}

/// Does a column of `state` have the type `name`, or an array of it?
fn used(state: &State, name: &str) -> bool {
    let array = format!("{name}[]");
    state
        .tables
        .iter()
        .flat_map(|t| &t.columns)
        .any(|c| c.sql_type == name || c.sql_type == array)
}

/// The operations that turn `before` into `after`.
///
/// In an order that can run: tables and columns appear before the keys
/// that use them; keys disappear before what they point to.
pub fn diff(before: &State, after: &State, ask: &mut dyn Ask) -> Vec<Operation> {
    let mut plan = Plan {
        enums: before
            .enums
            .iter()
            .chain(&after.enums)
            .map(|e| e.name.clone())
            .collect(),
        ..Plan::default()
    };
    let (views_before, views_after) = (views(before), views(after));
    let (before, after) = (&without_views(before), &without_views(after));
    plan.extensions_and_objects(before, after);
    let (first, last) = super::enums::changes(before, after, ask);
    plan.ops.extend(first);
    plan.gone_objects.extend(last);
    let tables = Tables::compare(before, after, ask);
    for (old, now) in &tables.renamed {
        plan.ops.push(Operation::RenameTable {
            from: old.name.clone(),
            to: now.name.clone(),
        });
    }
    for table in &tables.new {
        plan.new_table(table);
    }
    for (old, now) in &tables.kept {
        plan.kept_table(old, now, ask, &tables);
    }
    let ops = plan.finish(&tables.gone);
    with_views(ops, &views_before, &views_after)
}

/// Is `object` a view (`VIEW`, `MATERIALIZED VIEW`): made of the tables'
/// rows, made after them?
fn is_view(object: &ObjectState) -> bool {
    object.kind.ends_with("VIEW")
}

fn views(state: &State) -> Vec<ObjectState> {
    state
        .objects
        .iter()
        .filter(|o| is_view(o))
        .cloned()
        .collect()
}

fn without_views(state: &State) -> State {
    State {
        objects: state
            .objects
            .iter()
            .filter(|o| !is_view(o))
            .cloned()
            .collect(),
        ..state.clone()
    }
}

/// The views around the other operations: one changed or gone is dropped
/// first, and every view is dropped and made again when anything else
/// changes (a column a view reads cannot be changed under it); a new one,
/// or one made again, is made last, once its tables are there.
fn with_views(
    ops: Vec<Operation>,
    before: &[ObjectState],
    after: &[ObjectState],
) -> Vec<Operation> {
    let tables_change = !ops.is_empty();
    let mut out = Vec::new();
    let mut made = Vec::new();
    for view in before {
        let now = after.iter().find(|v| v.name == view.name);
        if now.is_none() || now != Some(view) || tables_change {
            out.push(Operation::DropObject {
                kind: view.kind.clone(),
                name: view.name.clone(),
            });
        }
        if let Some(now) = now
            && (now != view || tables_change)
        {
            made.push(Operation::CreateObject(now.clone()));
        }
    }
    for view in after {
        if !before.iter().any(|v| v.name == view.name) {
            made.push(Operation::CreateObject(view.clone()));
        }
    }
    out.extend(ops);
    out.extend(made);
    out
}

/// The operations found so far, by when they run.
#[derive(Default)]
struct Plan {
    /// In the order found; a key to drop goes first (`ops.insert(0, …)`).
    ops: Vec<Operation>,
    /// The foreign keys to add: once every table and column exists.
    keys: Vec<Operation>,
    /// The columns to drop: once no key points to them.
    drops: Vec<Operation>,
    /// The types, configurations and functions gone: last, once nothing
    /// uses them.
    gone_objects: Vec<Operation>,
    /// The names of the enumerated types, before and after: a column
    /// moving to or from one is converted through its text.
    enums: std::collections::BTreeSet<String>,
}

impl Plan {
    /// What the tables need comes first; an extension is never dropped.
    fn extensions_and_objects(&mut self, before: &State, after: &State) {
        for extension in &after.extensions {
            if !before.extensions.contains(extension) {
                self.ops.push(Operation::CreateExtension(extension.clone()));
            }
        }
        for object in &before.objects {
            match after.objects.iter().find(|o| o.name == object.name) {
                Some(now) if now == object => {}
                // Changed, while columns use it: dropping it would fail.
                Some(_) if object.kind == "TYPE" && used(before, &object.name) => {
                    self.ops.push(Operation::DropUsedObject {
                        kind: object.kind.clone(),
                        name: object.name.clone(),
                    })
                }
                // Changed: made again.
                Some(_) => self.ops.push(Operation::DropObject {
                    kind: object.kind.clone(),
                    name: object.name.clone(),
                }),
                None => self.gone_objects.push(Operation::DropObject {
                    kind: object.kind.clone(),
                    name: object.name.clone(),
                }),
            }
        }
        for object in &after.objects {
            if !before.objects.contains(object) {
                self.ops.push(Operation::CreateObject(object.clone()));
            }
        }
    }

    /// A new table: created without its keys, which wait for every table.
    fn new_table(&mut self, table: &TableState) {
        let mut bare = table.clone();
        for column in &mut bare.columns {
            if let Some(references) = column.references.take() {
                self.keys.push(Operation::AddForeignKey {
                    table: table.name.clone(),
                    column: column.name.clone(),
                    references,
                });
            }
        }
        self.ops.push(Operation::CreateTable(bare));
        extras(table, &mut self.ops);
    }

    /// The operations in the order they run.
    fn finish(mut self, gone: &[&TableState]) -> Vec<Operation> {
        self.ops.extend(self.drops);
        self.ops
            .extend(gone.iter().map(|t| Operation::DropTable(t.name.clone())));
        self.ops.extend(self.keys);
        self.ops.extend(self.gone_objects);
        self.ops
    }
}

/// The tables of two states: gone, new, kept (a renamed one among them,
/// under both its names).
struct Tables<'a> {
    gone: Vec<&'a TableState>,
    new: Vec<&'a TableState>,
    /// (the table before, the table now) for every table already there.
    kept: Vec<(&'a TableState, &'a TableState)>,
    renamed: Vec<(&'a TableState, &'a TableState)>,
}

impl<'a> Tables<'a> {
    /// Tables that are gone and tables that are new: renamed, when they
    /// have the same shape and `ask` says so, or not.
    fn compare(before: &'a State, after: &'a State, ask: &mut dyn Ask) -> Tables<'a> {
        let mut gone: Vec<&TableState> = before
            .tables
            .iter()
            .filter(|t| after.table(&t.name).is_none())
            .collect();
        let mut new: Vec<&TableState> = after
            .tables
            .iter()
            .filter(|t| before.table(&t.name).is_none())
            .collect();
        let mut kept: Vec<(&TableState, &TableState)> = before
            .tables
            .iter()
            .filter_map(|t| after.table(&t.name).map(|now| (t, now)))
            .collect();
        let mut renamed = Vec::new();
        new.retain(|now| {
            let found = gone
                .iter()
                .position(|old| same_shape(old, now) && ask.renamed_table(&old.name, &now.name));
            match found {
                Some(at) => {
                    renamed.push((gone.remove(at), *now));
                    false
                }
                None => true,
            }
        });
        kept.extend(renamed.iter().copied());
        Tables {
            gone,
            new,
            kept,
            renamed,
        }
    }

    /// A table's name now: a key to a renamed table follows it by itself,
    /// it is the same key.
    fn new_name(&self, table: &str) -> String {
        self.renamed
            .iter()
            .find(|(old, _)| old.name == table)
            .map_or_else(|| table.to_owned(), |(_, now)| now.name.clone())
    }
}
