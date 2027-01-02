//! A table in both states (perhaps renamed), compared: its columns gone,
//! new, renamed or changed, then its uniques, indexes and conditions.
//!
//! A column renamed is asked about ([`Ask::renamed_column`]); a
//! uniqueness or an index on it is then the same one, its columns read
//! under their new names (`constraints.rs`).

use super::constraints::ColumnRenames;
use super::{Ask, Operation, Plan, Tables, same_but_name};
use crate::postgres::migrations::state::{ColumnState, IndexState, TableState};

impl Plan {
    /// `old` as it was, `now` as it is (its name, if renamed, already
    /// changed by a `RenameTable`).
    pub(super) fn kept_table(
        &mut self,
        old: &TableState,
        now: &TableState,
        ask: &mut dyn Ask,
        tables: &Tables<'_>,
    ) {
        let (pairs, renames) = self.columns(old, now, ask);
        for (was, column) in pairs {
            self.column_changes(old, &now.name, was, column, tables);
        }
        // What goes first, what comes after: a name can be taken again.
        let mut comes = Vec::new();
        self.uniques(old, now, &renames, &mut comes);
        self.indexes(old, now, &renames, &mut comes);
        self.checks(old, now, &mut comes);
        self.ops.extend(comes);
    }

    /// The columns removed and added (renamed when `ask` says so), and the
    /// pairs (before, now) of the columns in both, to compare.
    fn columns<'t>(
        &mut self,
        old: &'t TableState,
        now: &'t TableState,
        ask: &mut dyn Ask,
    ) -> (Vec<(&'t ColumnState, &'t ColumnState)>, ColumnRenames) {
        let table = now.name.clone();
        let mut removed: Vec<&ColumnState> = old
            .columns
            .iter()
            .filter(|c| now.column(&c.name).is_none())
            .collect();
        let mut added: Vec<&ColumnState> = now
            .columns
            .iter()
            .filter(|c| old.column(&c.name).is_none())
            .collect();
        let mut pairs: Vec<(&ColumnState, &ColumnState)> = old
            .columns
            .iter()
            .filter_map(|c| now.column(&c.name).map(|n| (c, n)))
            .collect();
        // The columns that changed name here: an index or a uniqueness on
        // them is the same one.
        let mut renames: Vec<(String, String)> = Vec::new();
        added.retain(|column| {
            let found = removed.iter().position(|was| {
                same_but_name(was, column) && ask.renamed_column(&table, &was.name, &column.name)
            });
            match found {
                Some(at) => {
                    let was = removed.remove(at);
                    renames.push((was.name.clone(), column.name.clone()));
                    self.ops.push(Operation::RenameColumn {
                        table: table.clone(),
                        from: was.name.clone(),
                        to: column.name.clone(),
                    });
                    pairs.push((was, *column));
                    false
                }
                None => true,
            }
        });
        for column in added {
            let mut bare = column.clone();
            if let Some(references) = bare.references.take() {
                self.keys.push(Operation::AddForeignKey {
                    table: table.clone(),
                    column: column.name.clone(),
                    references,
                });
            }
            self.ops.push(Operation::AddColumn {
                table: table.clone(),
                column: bare,
            });
        }
        for column in removed {
            self.drops.push(Operation::DropColumn {
                table: table.clone(),
                column: column.name.clone(),
            });
        }
        (pairs, ColumnRenames(renames))
    }

    /// A column in both: its type, nullability, default, uniqueness and
    /// key, each changed on its own.
    fn column_changes(
        &mut self,
        old: &TableState,
        table: &str,
        was: &ColumnState,
        column: &ColumnState,
        tables: &Tables<'_>,
    ) {
        let table = table.to_owned();
        let name = column.name.clone();
        let enum_of = |sql: &str| self.enums.contains(sql.strip_suffix("[]").unwrap_or(sql));
        let (from_enum, into_enum) = (enum_of(&was.sql_type), enum_of(&column.sql_type));
        if was.sql_type != column.sql_type && (from_enum || into_enum) {
            self.ops.push(Operation::RetypeEnum {
                table: table.clone(),
                column: name.clone(),
                sql_type: column.sql_type.clone(),
                into_enum,
                default: was.default.clone(),
            });
        } else if was.sql_type != column.sql_type {
            self.ops.push(Operation::AlterType {
                table: table.clone(),
                column: name.clone(),
                from: was.sql_type.clone(),
                sql_type: column.sql_type.clone(),
            });
        }
        if was.nullable != column.nullable {
            self.ops.push(Operation::SetNullable {
                table: table.clone(),
                column: name.clone(),
                nullable: column.nullable,
            });
        }
        if was.default != column.default {
            self.ops.push(Operation::SetDefault {
                table: table.clone(),
                column: name.clone(),
                default: column.default.clone(),
            });
        }
        match (&was.unique, &column.unique) {
            (None, Some(unique)) => self.ops.push(Operation::AddColumnUnique {
                table: table.clone(),
                column: name.clone(),
                name: unique.clone(),
            }),
            (Some(unique), None) => self.ops.push(Operation::DropConstraint {
                table: table.clone(),
                name: unique.clone(),
            }),
            (Some(from), Some(to)) if from != to => self.ops.push(Operation::RenameConstraint {
                table: table.clone(),
                from: from.clone(),
                to: to.clone(),
            }),
            _ => {}
        }
        self.key_changes(old, &table, was, column, tables);
    }

    /// A column's foreign key: the same one (perhaps renamed, its index
    /// too, made or dropped), or dropped and added again.
    fn key_changes(
        &mut self,
        old: &TableState,
        table: &str,
        was: &ColumnState,
        column: &ColumnState,
        tables: &Tables<'_>,
    ) {
        // A key to a renamed table follows it: it is the same key.
        let same = match (&was.references, &column.references) {
            (Some(a), Some(b)) => {
                tables.new_name(&a.table) == b.table
                    && a.column == b.column
                    && a.on_delete == b.on_delete
                    && a.deferred == b.deferred
            }
            (None, None) => true,
            _ => false,
        };
        if let (true, Some(a), Some(b)) = (same, &was.references, &column.references) {
            // The same key under another name: the one the model now
            // gives, or the one a renamed table or column leads to.
            if a.name != b.name {
                self.ops.push(Operation::RenameConstraint {
                    table: table.to_owned(),
                    from: a.name.clone(),
                    to: b.name.clone(),
                });
            }
            match (a.unindexed, b.unindexed) {
                (false, false) if a.index != b.index => self.ops.push(Operation::RenameIndex {
                    from: a.index.clone(),
                    to: b.index.clone(),
                }),
                // The key stays: its index alone comes, or goes.
                (true, false) => self.ops.push(Operation::CreateIndex {
                    table: table.to_owned(),
                    index: IndexState {
                        name: b.index.clone(),
                        columns: vec![column.name.clone()],
                        unique: false,
                        sql: None,
                        condition: None,
                    },
                }),
                (false, true) => self.ops.push(Operation::DropIndex {
                    name: a.index.clone(),
                }),
                _ => {}
            }
        }
        if !same {
            if let Some(a) = &was.references {
                // Before anything it points to is dropped or changed,
                // and so before its table is renamed.
                self.ops.insert(
                    0,
                    Operation::DropForeignKey {
                        table: old.name.clone(),
                        column: was.name.clone(),
                        name: a.name.clone(),
                        index: a.index.clone(),
                    },
                );
            }
            if let Some(references) = &column.references {
                self.keys.push(Operation::AddForeignKey {
                    table: table.to_owned(),
                    column: column.name.clone(),
                    references: references.clone(),
                });
            }
        }
    }
}
