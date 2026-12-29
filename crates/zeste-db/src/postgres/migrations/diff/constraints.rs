//! A kept table's uniques, indexes and conditions: the same one under
//! another name is renamed, the others dropped and added.
//!
//! A drop runs at once, a rename or an addition after every drop of the
//! table (`comes`): a name dropped can be taken again.

use super::{Operation, Plan};
use crate::postgres::migrations::state::{IndexState, TableState};

/// The columns of a table that changed name: (from, to).
pub(super) struct ColumnRenames(pub(super) Vec<(String, String)>);

impl ColumnRenames {
    /// `columns` under their names now.
    pub(super) fn now(&self, columns: &[String]) -> Vec<String> {
        columns
            .iter()
            .map(|column| {
                self.0
                    .iter()
                    .find(|(from, _)| from == column)
                    .map_or_else(|| column.clone(), |(_, to)| to.clone())
            })
            .collect()
    }
}

impl Plan {
    /// The uniques: the same columns under another name renamed, the
    /// others dropped now and added in `comes`.
    pub(super) fn uniques(
        &mut self,
        old: &TableState,
        now: &TableState,
        renames: &ColumnRenames,
        comes: &mut Vec<Operation>,
    ) {
        let table = &now.name;
        for unique in &old.uniques {
            let columns = renames.now(&unique.columns);
            match now.uniques.iter().find(|u| u.columns == columns) {
                Some(same) if same.name != unique.name => comes.push(Operation::RenameConstraint {
                    table: table.clone(),
                    from: unique.name.clone(),
                    to: same.name.clone(),
                }),
                Some(_) => {}
                None => self.ops.push(Operation::DropConstraint {
                    table: table.clone(),
                    name: unique.name.clone(),
                }),
            }
        }
        for unique in &now.uniques {
            if !old
                .uniques
                .iter()
                .any(|u| renames.now(&u.columns) == unique.columns)
            {
                comes.push(Operation::AddUnique {
                    table: table.clone(),
                    unique: unique.clone(),
                });
            }
        }
    }

    /// The indexes, the same way as the uniques.
    pub(super) fn indexes(
        &mut self,
        old: &TableState,
        now: &TableState,
        renames: &ColumnRenames,
        comes: &mut Vec<Operation>,
    ) {
        let moved = |index: &IndexState| IndexState {
            columns: renames.now(&index.columns),
            ..index.clone()
        };
        for index in &old.indexes {
            let index = moved(index);
            match now.indexes.iter().find(|i| i.same_but_name(&index)) {
                Some(same) if same.name != index.name => comes.push(Operation::RenameIndex {
                    from: index.name.clone(),
                    to: same.name.clone(),
                }),
                Some(_) => {}
                None => self.ops.push(Operation::DropIndex {
                    name: index.name.clone(),
                }),
            }
        }
        for index in &now.indexes {
            if !old.indexes.iter().any(|i| moved(i).same_but_name(index)) {
                comes.push(Operation::CreateIndex {
                    table: now.name.clone(),
                    index: index.clone(),
                });
            }
        }
    }

    /// The conditions, by their SQL: the same condition under another name
    /// renamed.
    pub(super) fn checks(
        &mut self,
        old: &TableState,
        now: &TableState,
        comes: &mut Vec<Operation>,
    ) {
        let table = &now.name;
        for check in &old.checks {
            match now.checks.iter().find(|c| c.sql == check.sql) {
                Some(same) if same.name != check.name => comes.push(Operation::RenameConstraint {
                    table: table.clone(),
                    from: check.name.clone(),
                    to: same.name.clone(),
                }),
                Some(_) => {}
                None => self.ops.push(Operation::DropConstraint {
                    table: table.clone(),
                    name: check.name.clone(),
                }),
            }
        }
        for check in &now.checks {
            if !old.checks.iter().any(|c| c.sql == check.sql) {
                comes.push(Operation::AddCheck {
                    table: table.clone(),
                    check: check.clone(),
                });
            }
        }
    }
}
