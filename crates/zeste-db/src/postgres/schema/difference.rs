//! What a comparison of the models with a database finds: a
//! [`Difference`] (a table, a column, a key, a constraint that differs) and
//! [`NotChoices`] (values of a column of choices that are no choice), each
//! said in words by its `Display`.

use std::fmt;

use super::quote;

/// The values a column of choices holds that are not choices, each with
/// the number of its rows: what `check_choices` finds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotChoices {
    /// The table.
    pub table: String,
    /// The column of choices.
    pub column: String,
    /// Does the column's type keep such values (`#[choice(other)]`)?
    /// When it does not, reading one of these rows is an error.
    pub kept: bool,
    /// Each value and the rows that hold it, most rows first. A row of an
    /// array column may hold several.
    pub values: Vec<(String, i64)>,
    /// The rows that hold at least one of these values.
    pub in_rows: i64,
}

impl NotChoices {
    /// The rows that hold one of these values.
    pub fn rows(&self) -> i64 {
        self.in_rows
    }
}

impl fmt::Display for NotChoices {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let values: Vec<String> = self
            .values
            .iter()
            .map(|(value, rows)| format!("`{value}` ({rows})"))
            .collect();
        write!(
            f,
            "{}.{}: {} rows hold a value that is not a choice, {}: {}",
            self.table,
            self.column,
            self.rows(),
            match self.kept {
                true => "kept by its type",
                false => "and cannot be read",
            },
            values.join(", ")
        )
    }
}

/// One way in which the database does not match the models.
///
/// A variant's `table` and `column` are the table's and the column's
/// names; `model` and `database` are what each says (a type, a name).
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(
    missing_docs,
    reason = "the fields are named for what they hold, said once above"
)]
pub enum Difference {
    /// The model has a table the database has not.
    MissingTable { table: String },
    /// The model has a column the table has not: reading the model fails.
    MissingColumn { table: String, column: String },
    /// The table has a column the model does not know. Harmless for reading;
    /// when `required` (NOT NULL), an insert through the model may fail.
    UnknownColumn {
        table: String,
        column: String,
        required: bool,
    },
    /// The model and the table disagree on the column's type.
    Type {
        table: String,
        column: String,
        model: String,
        database: String,
    },
    /// The model and the table disagree on whether the column can be NULL.
    Nullability {
        table: String,
        column: String,
        model_nullable: bool,
    },
    /// A constraint or an index the models and the database both have,
    /// under two names: a migration that drops or renames it would not
    /// find it. The model can take the database's name (`constraint =`,
    /// `index =`, `unique =`, `name =`), or the database the model's
    /// ([`Difference::rename`]).
    Name {
        table: String,
        /// What it is: `the key on (group_id)`.
        what: String,
        model: String,
        database: String,
        /// It is an index (else a constraint).
        index: bool,
    },
    /// A constraint or an index the models declare and the database has
    /// not.
    MissingConstraint {
        table: String,
        /// What it is: `unique (code)`.
        what: String,
        name: String,
    },
    /// A constraint or an index of the database that no model declares.
    UnknownConstraint {
        table: String,
        name: String,
        /// As PostgreSQL writes it.
        definition: String,
    },
    /// An enumerated type (`#[derive(EnumType)]`) the database has not.
    MissingType { name: String },
    /// An enumerated type whose labels differ: those the database lacks
    /// (writing them fails), those the model lacks (reading them fails).
    EnumLabels {
        name: String,
        not_in_database: Vec<String>,
        not_in_model: Vec<String>,
    },
    /// The same labels in another order: the database sorts by its own.
    /// Said, not an error.
    EnumOrder {
        name: String,
        model: Vec<String>,
        database: Vec<String>,
    },
}

impl Difference {
    /// The statement that gives the database the model's name, for a
    /// difference of names.
    pub fn rename(&self) -> Option<String> {
        match self {
            Difference::Name {
                table,
                model,
                database,
                index,
                ..
            } => Some(match index {
                true => format!(
                    "ALTER INDEX {} RENAME TO {};",
                    quote(database),
                    quote(model)
                ),
                false => format!(
                    "ALTER TABLE {} RENAME CONSTRAINT {} TO {};",
                    quote(table),
                    quote(database),
                    quote(model)
                ),
            }),
            _ => None,
        }
    }
}

impl fmt::Display for Difference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Difference::MissingTable { table } => write!(f, "{table}: the table does not exist"),
            Difference::MissingColumn { table, column } => {
                write!(f, "{table}.{column}: in the model, not in the database")
            }
            Difference::UnknownColumn {
                table,
                column,
                required,
            } => write!(
                f,
                "{table}.{column}: in the database, not in the model{}",
                if *required { " (NOT NULL)" } else { "" }
            ),
            Difference::Type {
                table,
                column,
                model,
                database,
            } => write!(
                f,
                "{table}.{column}: the model says {model}, the database {database}"
            ),
            Difference::Nullability {
                table,
                column,
                model_nullable,
            } => {
                let (model, database) = if *model_nullable {
                    ("nullable", "NOT NULL")
                } else {
                    ("not nullable", "nullable")
                };
                write!(
                    f,
                    "{table}.{column}: {model} in the model, {database} in the database"
                )
            }
            Difference::Name {
                table,
                what,
                model,
                database,
                ..
            } => write!(
                f,
                "{table}: {what} is `{database}` in the database, `{model}` in the models"
            ),
            Difference::MissingConstraint { table, what, name } => {
                write!(
                    f,
                    "{table}: {what} `{name}`: in the models, not in the database"
                )
            }
            Difference::UnknownConstraint {
                table,
                name,
                definition,
            } => write!(
                f,
                "{table}: `{name}`: in the database, not in the models ({definition})"
            ),
            Difference::MissingType { .. }
            | Difference::EnumLabels { .. }
            | Difference::EnumOrder { .. } => enum_difference(self, f),
        }
    }
}

/// What differs of an enumerated type, in words.
fn enum_difference(difference: &Difference, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match difference {
        Difference::MissingType { name } => {
            write!(f, "the enumerated type {name} does not exist: migrate")
        }
        Difference::EnumLabels {
            name,
            not_in_database,
            not_in_model,
        } => {
            let mut said = Vec::new();
            if !not_in_database.is_empty() {
                said.push(format!(
                    "{} not in the database (writing them fails: migrate)",
                    not_in_database.join(", ")
                ));
            }
            if !not_in_model.is_empty() {
                said.push(format!(
                    "{} not in the model (rows holding them cannot be read: add the variants)",
                    not_in_model.join(", ")
                ));
            }
            write!(f, "the enumerated type {name}: {}", said.join("; "))
        }
        Difference::EnumOrder {
            name,
            model,
            database,
        } => write!(
            f,
            "the enumerated type {name}: its labels are {} in the database, {} in the model              (rows sort in the database's order)",
            database.join(", "),
            model.join(", ")
        ),
        _ => Ok(()),
    }
}
