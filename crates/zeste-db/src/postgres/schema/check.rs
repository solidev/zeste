//! Comparing the models with an existing database: its columns
//! ([`Db::check_schema`]), the values of its columns of choices
//! ([`Db::check_choices`]) and its foreign keys ([`Db::check_foreign`]).
//!
//! Each reads PostgreSQL's catalog (`information_schema`, `pg_catalog`)
//! and returns what differs, nothing when the models describe the tables
//! faithfully: the tool of a transition from Django.

use std::collections::BTreeSet;

use zeste_query::{Table, Value};

use super::{Difference, NotChoices, quote};
use crate::Db;
use crate::Error;

impl Db {
    /// Compares the models with the tables of the connection's schema. An
    /// empty result means every model can be read and written as declared.
    ///
    /// Compared: the existence of tables and columns, column types and
    /// nullability, the labels of enumerated types
    /// ([`Db::check_enum_types`]). Not compared: defaults, constraints, indexes, and tables
    /// no model describes.
    pub async fn check_schema(&self, tables: &[Table]) -> Result<Vec<Difference>, Error> {
        let mut differences = Vec::new();
        let names: BTreeSet<&str> = tables.iter().map(|t| t.name).collect();
        for table in tables {
            let actual = self.columns_of(table.name).await?;
            if actual.is_empty() {
                differences.push(Difference::MissingTable {
                    table: table.name.to_owned(),
                });
                continue;
            }
            compare_columns(table, &actual, &mut differences);
        }
        for link in tables.iter().flat_map(|t| t.links) {
            if names.contains(link.name) {
                continue;
            }
            let actual = self.columns_of(link.name).await?;
            if actual.is_empty() {
                differences.push(Difference::MissingTable {
                    table: link.name.to_owned(),
                });
                continue;
            }
            for column in [link.from_column, link.to_column] {
                if !actual.iter().any(|(name, _, _)| name == column) {
                    differences.push(Difference::MissingColumn {
                        table: link.name.to_owned(),
                        column: column.to_owned(),
                    });
                }
            }
        }
        differences.extend(self.check_enum_types(tables).await?);
        differences.dedup();
        Ok(differences)
    }

    /// The values that are not choices, in the columns whose type is an
    /// enum of choices (`#[derive(TextChoices)]`): what a table holds from
    /// before its choices were written. One query per such column, which
    /// reads the whole table. A table or a column the database has not is
    /// passed over: [`Db::check_schema`] tells it.
    pub async fn check_choices(&self, tables: &[Table]) -> Result<Vec<NotChoices>, Error> {
        let mut found = Vec::new();
        for table in tables {
            let with_choices: Vec<_> = table
                .columns
                .iter()
                .filter_map(|column| Some((column, column.choices?)))
                .collect();
            if with_choices.is_empty() {
                continue;
            }
            let actual = self.columns_of(table.name).await?;
            for (column, choices) in with_choices {
                if !actual.iter().any(|(name, _, _)| name == column.name) {
                    continue;
                }
                let (name, known) = (quote(column.name), choices.values);
                // Each row's values: the column's, or, for an array of
                // choices, its elements (once each per row).
                let each = match column.sql_type.ends_with("[]") {
                    true => format!(
                        "SELECT DISTINCT t.ctid AS row, v.value::text AS value \
                         FROM {} t CROSS JOIN LATERAL unnest(t.{name}) AS v(value)",
                        quote(table.name)
                    ),
                    false => format!(
                        "SELECT ctid AS row, {name}::text AS value FROM {}",
                        quote(table.name)
                    ),
                };
                let known = [Value::TextArray(
                    known.iter().map(|(value, _)| (*value).to_owned()).collect(),
                )];
                let outside = format!(
                    "SELECT row, value FROM ({each}) AS e \
                     WHERE value IS NOT NULL AND value <> ALL($1)"
                );
                let values: Vec<(String, i64)> = self
                    .query_sql(
                        &format!(
                            "SELECT value, count(*) FROM ({outside}) AS o \
                             GROUP BY 1 ORDER BY 2 DESC, 1"
                        ),
                        &known,
                    )
                    .await?;
                if !values.is_empty() {
                    let rows: Vec<(i64,)> = self
                        .query_sql(
                            &format!("SELECT count(DISTINCT row) FROM ({outside}) AS o"),
                            &known,
                        )
                        .await?;
                    found.push(NotChoices {
                        table: table.name.to_owned(),
                        column: column.name.to_owned(),
                        kept: choices.open,
                        values,
                        in_rows: rows[0].0,
                    });
                }
            }
        }
        Ok(found)
    }

    /// Checks the foreign tables ([`Table::foreign`]): each exists, with its
    /// primary key and its key columns, and each key column has a foreign
    /// key to the table it says. Their other columns are not looked at.
    pub async fn check_foreign(&self, tables: &[Table]) -> Result<Vec<Difference>, Error> {
        let mut differences = Vec::new();
        for table in tables {
            let actual = self.columns_of(table.name).await?;
            if actual.is_empty() {
                differences.push(Difference::MissingTable {
                    table: table.name.to_owned(),
                });
                continue;
            }
            // column -> table pointed to, for every foreign key of one column.
            let keys: Vec<(String, String)> = self
                .query_sql(
                    "SELECT a.attname::text, c.confrelid::regclass::text \
                     FROM pg_constraint c \
                     JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = c.conkey[1] \
                     WHERE c.conrelid = to_regclass($1) AND c.contype = 'f' \
                       AND array_length(c.conkey, 1) = 1",
                    &[Value::Text(quote(table.name))],
                )
                .await?;
            let names =
                std::iter::once(table.primary_key).chain(table.columns.iter().map(|c| c.name));
            for name in names {
                if !actual.iter().any(|(n, _, _)| n == name) {
                    differences.push(Difference::MissingColumn {
                        table: table.name.to_owned(),
                        column: name.to_owned(),
                    });
                }
            }
            for column in table.columns {
                let Some(to) = column.references else {
                    continue;
                };
                let has = keys
                    .iter()
                    .any(|(c, t)| c == column.name && t.trim_matches('"') == to.table);
                if !has && actual.iter().any(|(n, _, _)| n == column.name) {
                    differences.push(Difference::MissingConstraint {
                        table: table.name.to_owned(),
                        what: format!("the key on ({}) to {}", column.name, to.table),
                        name: column.name.to_owned(),
                    });
                }
            }
        }
        differences.dedup();
        Ok(differences)
    }
}

/// Is it one type? PostgreSQL writes `numeric(10,2)` what a model may
/// write `numeric(10, 2)`: the spaces beside a comma or a parenthesis say
/// nothing, those between two words do (`double precision`).
fn same_type(model: &str, database: &str) -> bool {
    let spaced = |text: &str| {
        let text = text.replace(',', " , ").replace('(', " ( ");
        text.replace(')', " ) ")
            .split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<String>>()
    };
    model == database || spaced(model) == spaced(database)
}

/// A table's columns, the models' and the database's (name, type, not
/// null): those missing, of another type or nullability, and those no
/// model has.
fn compare_columns(
    table: &Table,
    actual: &[(String, String, bool)],
    differences: &mut Vec<Difference>,
) {
    for column in table.columns {
        let found = actual.iter().find(|(name, _, _)| name == column.name);
        let Some((_, sql_type, not_null)) = found else {
            differences.push(Difference::MissingColumn {
                table: table.name.to_owned(),
                column: column.name.to_owned(),
            });
            continue;
        };
        if !same_type(column.sql_type, sql_type) {
            differences.push(Difference::Type {
                table: table.name.to_owned(),
                column: column.name.to_owned(),
                model: column.sql_type.to_owned(),
                database: sql_type.clone(),
            });
        }
        if *not_null == column.nullable {
            differences.push(Difference::Nullability {
                table: table.name.to_owned(),
                column: column.name.to_owned(),
                model_nullable: column.nullable,
            });
        }
    }
    for (name, _, not_null) in actual {
        if !table.columns.iter().any(|c| c.name == name) {
            differences.push(Difference::UnknownColumn {
                table: table.name.to_owned(),
                column: name.clone(),
                required: *not_null,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::same_type;

    #[test]
    fn spaces_do_not_make_another_type() {
        assert!(same_type("numeric(10, 2)", "numeric(10,2)"));
        assert!(same_type("numeric( 10,2 )[]", "numeric(10,2)[]"));
        assert!(same_type("geography(Point, 4326)", "geography(Point,4326)"));
        assert!(!same_type("numeric(10, 2)", "numeric(10,3)"));
        assert!(!same_type("double precision", "doubleprecision"));
    }
}
