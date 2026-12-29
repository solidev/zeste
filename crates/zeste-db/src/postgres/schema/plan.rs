//! [`Db::plan_migration`]: the statements that bring a database closer to
//! the models, each with how much care it asks ([`Care`]) and why, and
//! [`migration`], their text as a draft to review.

use zeste_query::Table;

use super::ddl::{column_ddl, column_keys, create_link, create_table, link_keys};
use super::{Difference, quote};
use crate::Db;
use crate::Error;

/// How much care a change of the schema asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Care {
    /// Adds something, or loosens a rule: nothing that exists is touched.
    Safe,
    /// Can fail or take long on a table with rows, for the reason given:
    /// to read before it is applied.
    Check(&'static str),
    /// Loses data. Written in the migration as a comment: whoever applies
    /// it removes the comment.
    Destructive,
}

/// One statement that brings the database closer to the models, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// The statement.
    pub sql: String,
    /// How much care it asks for.
    pub care: Care,
    /// What the statement answers.
    pub why: String,
}

/// The text of a migration: the changes in order, each with its reason, the
/// destructive ones as comments. To review, complete and save as a
/// versioned file: it is a draft, not something to apply unread.
///
/// What a comparison of the models with the database cannot know is not in
/// it: a renamed column or table is a removal and an addition; the values
/// a new required column takes for the rows that exist; defaults, unique
/// and check constraints, indexes other than those of foreign keys.
pub fn migration(changes: &[Change]) -> String {
    let mut out = String::new();
    for change in changes {
        out.push_str(&format!("-- {}\n", change.why));
        match change.care {
            Care::Safe => out.push_str(&change.sql),
            Care::Check(reason) => out.push_str(&format!("-- CHECK: {reason}\n{}", change.sql)),
            Care::Destructive => {
                out.push_str("-- DESTRUCTIVE: remove the comment to apply it.\n");
                for line in change.sql.lines() {
                    out.push_str(&format!("-- {line}\n"));
                }
                out.pop();
            }
        }
        out.push_str("\n\n");
    }
    out
}

impl Db {
    /// The statements that would make the database match the models: what
    /// [`Db::check_schema`] finds, each difference answered by the change
    /// that removes it. Nothing is run. See [`migration`] for what the
    /// result is and is not.
    pub async fn plan_migration(&self, tables: &[Table]) -> Result<Vec<Change>, Error> {
        let differences = self.check_schema(tables).await?;
        let mut planning = Planning {
            tables,
            changes: Vec::new(),
            keys: Vec::new(),
        };
        for difference in differences {
            planning.answer(&difference);
        }
        Ok(planning.finish())
    }
}

/// The changes planned so far.
struct Planning<'a> {
    tables: &'a [Table],
    changes: Vec<Change>,
    /// The keys, with why: last, since they may point to a table created
    /// further down.
    keys: Vec<(String, String)>,
}

impl Planning<'_> {
    fn change(&mut self, sql: String, care: Care, why: &str) {
        self.changes.push(Change {
            sql,
            care,
            why: why.to_owned(),
        })
    }

    /// The change that removes `difference`, if it is one `check_schema`
    /// finds.
    fn answer(&mut self, difference: &Difference) {
        let why = difference.to_string();
        match difference {
            Difference::MissingTable { table } => self.missing_table(table, &why),
            Difference::MissingColumn { table, column } => self.missing_column(table, column, &why),
            Difference::UnknownColumn { table, column, .. } => self.change(
                format!(
                    "ALTER TABLE {} DROP COLUMN {};",
                    quote(table),
                    quote(column)
                ),
                Care::Destructive,
                &why,
            ),
            Difference::Type {
                table,
                column,
                model,
                ..
            } => self.change(
                format!(
                    "ALTER TABLE {} ALTER COLUMN {} TYPE {model} USING {}::{model};",
                    quote(table),
                    quote(column),
                    quote(column)
                ),
                Care::Check(
                    "rewrites the table, and fails on a value the new type does not accept",
                ),
                &why,
            ),
            Difference::Nullability {
                table,
                column,
                model_nullable,
            } => {
                let alter = format!(
                    "ALTER TABLE {} ALTER COLUMN {}",
                    quote(table),
                    quote(column)
                );
                match model_nullable {
                    true => self.change(format!("{alter} DROP NOT NULL;"), Care::Safe, &why),
                    false => self.change(
                        format!("{alter} SET NOT NULL;"),
                        Care::Check("fails while a row has no value"),
                        &why,
                    ),
                }
            }
            // Not what `check_schema` finds; an enumerated type's labels
            // are its migrations' (`ALTER TYPE`), not a column's change.
            Difference::Name { .. }
            | Difference::MissingConstraint { .. }
            | Difference::UnknownConstraint { .. }
            | Difference::MissingType { .. }
            | Difference::EnumLabels { .. }
            | Difference::EnumOrder { .. } => {}
        }
    }

    /// A model's table or a link table, created; its keys kept for the end.
    fn missing_table(&mut self, table: &str, why: &str) {
        let tables = self.tables;
        if let Some(table) = tables.iter().find(|t| t.name == table) {
            self.change(create_table(table), Care::Safe, why);
            for column in table.columns {
                self.keys.extend(
                    column_keys(table, column)
                        .into_iter()
                        .map(|sql| (sql, why.to_owned())),
                );
            }
        } else if let Some(link) = tables
            .iter()
            .flat_map(|t| t.links)
            .find(|l| l.name == table)
        {
            self.change(create_link(link), Care::Safe, why);
            self.keys
                .extend(link_keys(link).into_iter().map(|sql| (sql, why.to_owned())));
        }
    }

    /// A column added; a required one added empty, to fill, then required.
    fn missing_column(&mut self, table: &str, column: &str, why: &str) {
        let Some(table) = self.tables.iter().find(|t| t.name == table) else {
            return;
        };
        let Some(def) = table.columns.iter().find(|c| c.name == column) else {
            return;
        };
        let add = format!("ALTER TABLE {} ADD COLUMN", quote(table.name));
        if def.nullable || def.default.is_some() {
            self.change(format!("{add} {};", column_ddl(def)), Care::Safe, why);
        } else {
            // The rows that exist have no value for it: it is
            // added empty, to fill, then required.
            let name = quote(def.name);
            self.change(format!("{add} {name} {};", def.sql_type), Care::Safe, why);
            self.change(
                format!(
                    "ALTER TABLE {} ALTER COLUMN {name} SET NOT NULL;",
                    quote(table.name)
                ),
                Care::Check(
                    "the rows that exist need a value first: write the UPDATE \
                     that gives it above this line",
                ),
                why,
            );
        }
        self.keys.extend(
            column_keys(table, def)
                .into_iter()
                .map(|sql| (sql, why.to_owned())),
        );
    }

    /// The changes, then the keys.
    fn finish(mut self) -> Vec<Change> {
        self.changes
            .extend(self.keys.into_iter().map(|(sql, why)| Change {
                sql,
                care: Care::Safe,
                why,
            }));
        self.changes
    }
}
