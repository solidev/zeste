//! One table's state, read from the catalog's rows (`catalog.rs`): its
//! columns, its primary key, its constraints by kind, its indexes.
//!
//! What a model cannot say of the table is not skipped: it is a
//! [`Problem`] of the table, and the reading goes on, so that every
//! problem of a table is said at once.

use std::collections::BTreeMap;

use super::{Constraint, Index, Inspected, Problem, check_sql, index_sql};
use crate::Error;
use crate::postgres::migrations::{
    CheckState, ColumnState, IndexState, ReferenceState, TableState, UniqueState,
};
use crate::postgres::row::{Row, get};

/// The state of `table`, from the catalog's rows of every table: its
/// problems go to `out.problems`, its columns' comments to `out.comments`.
/// The indexes a foreign key owns are marked `owned`, so that they are not
/// read again as indexes of their own.
pub(super) fn read(
    table: &str,
    columns: &[Row],
    constraints: &[Constraint],
    indexes: &mut [Index],
    out: &mut Inspected,
) -> Result<TableState, Error> {
    let Inspected {
        problems,
        comments,
        notes,
        ..
    } = out;
    let mut reading = Reading {
        table,
        state: TableState {
            name: table.to_owned(),
            columns: Vec::new(),
            uniques: Vec::new(),
            indexes: Vec::new(),
            checks: Vec::new(),
        },
        problems,
        notes,
        serials: Vec::new(),
    };
    reading.columns(columns, comments)?;
    let mine: Vec<&Constraint> = constraints.iter().filter(|c| c.table == table).collect();
    let mut my_indexes: Vec<&mut Index> = indexes.iter_mut().filter(|i| i.table == table).collect();
    reading.primary_key(&mine);
    reading.serial_key();
    reading.identities();
    for constraint in &mine {
        reading.constraint(constraint, &mut my_indexes);
    }
    reading.indexes(my_indexes);
    Ok(reading.finish())
}

/// A table being read: its state so far, and where its problems go.
struct Reading<'a> {
    table: &'a str,
    state: TableState,
    problems: &'a mut Vec<Problem>,
    notes: &'a mut Vec<String>,
    /// The columns numbered by a sequence of their own (`bigserial`).
    serials: Vec<String>,
}

impl Reading<'_> {
    fn problem(&mut self, what: String) {
        self.problems.push(Problem {
            table: self.table.to_owned(),
            what,
        })
    }

    /// The table's columns, in order, from the rows of every table's.
    fn columns(
        &mut self,
        rows: &[Row],
        comments: &mut BTreeMap<(String, String), String>,
    ) -> Result<(), Error> {
        let table = self.table;
        for row in rows.iter() {
            if get::<String>(row, 0)? != *table {
                continue;
            }
            let name: String = get(row, 1)?;
            let identity: String = get(row, 4)?;
            let generated: String = get(row, 5)?;
            let expression: Option<String> = get(row, 6)?;
            if let Some(comment) = get::<Option<String>>(row, 7)?
                && !comment.trim().is_empty()
            {
                comments.insert((table.to_owned(), name.clone()), comment.trim().to_owned());
            }
            if identity == "a" {
                self.problem(format!(
                    "`{name}` is GENERATED ALWAYS AS IDENTITY: zeste writes BY DEFAULT"
                ));
            }
            if !generated.is_empty() && generated != "s" {
                self.problem(format!("`{name}` is a virtual generated column"));
            }
            if get(row, 8)? {
                self.serials.push(name.clone());
            }
            let (default, generated) = match generated.is_empty() {
                true => (expression, None),
                false => (None, expression),
            };
            self.state.columns.push(ColumnState {
                name,
                sql_type: get(row, 2)?,
                nullable: !get::<bool>(row, 3)?,
                primary_key: false,
                unique: None,
                default,
                references: None,
                manual_key: identity.is_empty(),
                key_name: None,
                generated,
            });
        }
        Ok(())
    }

    /// The primary key: one column, or a problem.
    #[allow(
        clippy::expect_used,
        reason = "a developer's command; a constraint's column is a column of its table, by the catalog"
    )]
    fn primary_key(&mut self, mine: &[&Constraint]) {
        let table = self.table;
        match mine.iter().find(|c| c.kind == "p") {
            Some(key) if key.columns.len() == 1 => {
                let column = self
                    .state
                    .columns
                    .iter_mut()
                    .find(|c| c.name == key.columns[0])
                    .expect("the key's column is a column");
                column.primary_key = true;
                if key.name != format!("{table}_pkey") {
                    column.key_name = Some(key.name.clone());
                }
            }
            Some(key) => self.problem(format!(
                "a primary key on several columns ({})",
                key.columns.join(", ")
            )),
            None => self.problem("no primary key".to_owned()),
        }
    }

    /// A `bigserial` key is numbered by the database as an identity is: a
    /// plain key for a model. Another column that takes its values from a
    /// sequence keeps its default, and is said: no migration makes the
    /// sequence.
    fn serial_key(&mut self) {
        for column in &mut self.state.columns {
            if column.primary_key && self.serials.contains(&column.name) {
                column.manual_key = false;
                column.default = None;
            }
            if column
                .default
                .as_ref()
                .is_some_and(|d| d.starts_with("nextval("))
            {
                self.notes.push(format!(
                    "{}.{} takes its values from a sequence, which no migration makes: write its \
                     CREATE SEQUENCE in the first one",
                    self.table, column.name
                ));
            }
        }
    }

    /// An identity is the primary key's only: another one is a problem,
    /// and no column but the key is `manual_key`.
    fn identities(&mut self) {
        let mut identities = Vec::new();
        for column in &mut self.state.columns {
            if !column.primary_key {
                if !column.manual_key {
                    identities.push(column.name.clone());
                }
                column.manual_key = false;
            }
        }
        for name in identities {
            self.problem(format!("`{name}` is an identity and not the primary key"));
        }
    }

    fn constraint(&mut self, constraint: &Constraint, my_indexes: &mut [&mut Index]) {
        match constraint.kind.as_str() {
            "p" => {}
            "u" => self.unique(constraint),
            "c" => match check_sql(&constraint.definition) {
                Some(sql) if !constraint.definition.ends_with("NOT VALID") => {
                    self.state.checks.push(CheckState {
                        name: constraint.name.clone(),
                        sql,
                    })
                }
                _ => self.problem(format!(
                    "`{}` is not a plain condition: {}",
                    constraint.name, constraint.definition
                )),
            },
            "f" => self.foreign_key(constraint, my_indexes),
            "x" => self.problem(format!("`{}` is an exclusion constraint", constraint.name)),
            "t" => self.problem(format!("`{}` is a constraint trigger", constraint.name)),
            other => self.problem(format!(
                "`{}`: a constraint of kind {other}",
                constraint.name
            )),
        }
    }

    /// A uniqueness: the column's own when it is on one column (and the
    /// column has none yet), else one of the table's.
    fn unique(&mut self, constraint: &Constraint) {
        let columns = constraint.columns.join(", ");
        // PostgreSQL quotes the names that need it.
        let bare = constraint.definition.replace('"', "");
        let nulls_not_distinct = bare == format!("UNIQUE NULLS NOT DISTINCT ({columns})");
        if bare != format!("UNIQUE ({columns})") && !nulls_not_distinct {
            self.problem(format!(
                "`{}` is not a plain uniqueness: {}",
                constraint.name, constraint.definition
            ));
            return;
        }
        let column = match constraint.columns.as_slice() {
            [one] if !nulls_not_distinct => self.state.columns.iter_mut().find(|c| c.name == *one),
            _ => None,
        };
        match column {
            Some(column) if column.unique.is_none() => {
                column.unique = Some(constraint.name.clone())
            }
            _ => self.state.uniques.push(UniqueState {
                name: constraint.name.clone(),
                columns: constraint.columns.clone(),
                nulls_not_distinct,
            }),
        }
    }

    /// A foreign key, as its column's `references`, with the index it
    /// owns; what a model's key cannot say is a problem.
    #[allow(
        clippy::expect_used,
        reason = "a developer's command; a constraint's column is a column of its table, by the catalog"
    )]
    fn foreign_key(&mut self, constraint: &Constraint, my_indexes: &mut [&mut Index]) {
        let table = self.table;
        let columns = constraint.columns.join(", ");
        let [column] = constraint.columns.as_slice() else {
            self.problem(format!(
                "`{}` is a key on several columns ({columns})",
                constraint.name
            ));
            return;
        };
        let on_delete = match key_rule(constraint) {
            Ok(on_delete) => on_delete,
            Err(problem) => return self.problem(problem),
        };
        let [target_column] = constraint.target_columns.as_slice() else {
            return;
        };
        if constraint.target.contains('.') {
            self.problem(format!(
                "`{}` points to a table of another schema ({})",
                constraint.name, constraint.target
            ));
            return;
        }
        // Its index: a plain one on the column alone.
        let index = my_indexes
            .iter_mut()
            .filter(|i| {
                !i.owned
                    && !i.primary
                    && i.plain
                    && i.condition.is_none()
                    && !i.unique
                    && i.columns == constraint.columns
            })
            .min_by_key(|i| i.name.clone());
        let (index, unindexed) = match index {
            Some(index) => {
                index.owned = true;
                (index.name.clone(), false)
            }
            None => (format!("{table}_{column}_idx"), true),
        };
        let state_column = self
            .state
            .columns
            .iter_mut()
            .find(|c| c.name == *column)
            .expect("the key's column is a column");
        state_column.references = Some(ReferenceState {
            table: constraint.target.clone(),
            column: target_column.clone(),
            on_delete: on_delete.map(str::to_owned),
            name: constraint.name.clone(),
            index,
            deferred: constraint.deferred,
            unindexed,
        });
    }

    /// The indexes no constraint owns.
    fn indexes(&mut self, my_indexes: Vec<&mut Index>) {
        for index in my_indexes {
            if index.owned || index.primary {
                continue;
            }
            // On columns: a plain index, or a unique one (partial or
            // not: `#[unique(on(..), where = "…", index)]`); the others
            // are written by hand.
            let on_columns = index.plain && (index.unique || index.condition.is_none());
            self.state.indexes.push(match on_columns {
                true => IndexState {
                    name: index.name.clone(),
                    columns: index.columns.clone(),
                    unique: index.unique,
                    sql: None,
                    condition: index.condition.clone(),
                },
                false => IndexState {
                    name: index.name.clone(),
                    columns: Vec::new(),
                    unique: index.unique,
                    sql: Some(index_sql(&index.definition)),
                    condition: None,
                },
            });
        }
    }

    /// The state, its uniques, indexes and conditions by name.
    fn finish(mut self) -> TableState {
        self.state.uniques.sort_by(|a, b| a.name.cmp(&b.name));
        self.state.indexes.sort_by(|a, b| a.name.cmp(&b.name));
        self.state.checks.sort_by(|a, b| a.name.cmp(&b.name));
        self.state
    }
}

/// What a key does on delete (`None`: nothing), or why a model's key
/// cannot say it: a default set on delete, an action on update, deferrable
/// and not deferred at first, not validated, a `MATCH`.
fn key_rule(constraint: &Constraint) -> Result<Option<&'static str>, String> {
    let on_delete = match constraint.on_delete.as_str() {
        "a" => None,
        "c" => Some("cascade"),
        "n" => Some("set_null"),
        "r" => Some("restrict"),
        _ => return Err(format!("`{}` sets the default on delete", constraint.name)),
    };
    if constraint.on_update != "a" {
        return Err(format!("`{}` acts on update", constraint.name));
    }
    if constraint.deferrable != constraint.deferred {
        return Err(format!(
            "`{}` is deferrable and not deferred at first",
            constraint.name
        ));
    }
    if constraint.definition.ends_with("NOT VALID") || constraint.definition.contains(" MATCH ") {
        return Err(format!(
            "`{}` is not a plain key: {}",
            constraint.name, constraint.definition
        ));
    }
    Ok(on_delete)
}
