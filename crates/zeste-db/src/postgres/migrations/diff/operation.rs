//! [`Operation`]: one change of a schema, what [`diff`](super::diff)
//! returns, and its summary, the words a migration is named and commented
//! with.

use crate::postgres::migrations::enums::{EnumColumn, EnumState, LabelPlace};
use crate::postgres::migrations::state::{
    CheckState, ColumnState, IndexState, ObjectState, ReferenceState, TableState, UniqueState,
};

/// One change of the schema.
///
/// A variant's fields are named for what they hold: `table` the table's
/// name, `column` the column's, `name` the constraint's or the index's,
/// `from` and `to` a rename's two names.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(
    missing_docs,
    reason = "the fields are named for what they hold, said once above"
)]
pub enum Operation {
    /// An extension the tables need, when the database does not have it.
    CreateExtension(String),
    /// A type or a configuration, by its own statements.
    CreateObject(ObjectState),
    /// A type, a configuration or a function goes (`kind` is what follows
    /// `DROP`).
    DropObject { kind: String, name: String },
    /// A type declared as SQL that changed while columns use it: dropped
    /// (and made again) only once someone has written the change.
    DropUsedObject { kind: String, name: String },
    /// An enumerated type, with its labels.
    CreateEnum(EnumState),
    /// An enumerated type goes, once no column uses it.
    DropEnum(String),
    /// A label added to an enumerated type, in its place: alone in its
    /// migration.
    AddEnumValue {
        name: String,
        value: String,
        place: LabelPlace,
    },
    /// A label of an enumerated type renamed.
    RenameEnumValue {
        name: String,
        from: String,
        to: String,
    },
    /// An enumerated type replaced by one with these labels (a label
    /// `removed`, or another order), its `columns` converted.
    ReplaceEnum {
        name: String,
        labels: Vec<String>,
        removed: Vec<String>,
        columns: Vec<EnumColumn>,
    },
    /// A column that becomes of an enumerated type (`into_enum`), or stops
    /// being of one, its `default` set again.
    RetypeEnum {
        table: String,
        column: String,
        sql_type: String,
        into_enum: bool,
        default: Option<String>,
    },
    /// The table, without its foreign keys: they are operations of their
    /// own, so that they can wait for the tables they point to.
    CreateTable(TableState),
    /// The table goes, with its rows.
    DropTable(String),
    /// The table is renamed: a key to it follows it.
    RenameTable { from: String, to: String },
    /// A column is added (a required one with a step for its values:
    /// [`TO_COMPLETE`](super::TO_COMPLETE)).
    AddColumn { table: String, column: ColumnState },
    /// A column goes, with its values.
    DropColumn { table: String, column: String },
    /// A column is renamed.
    RenameColumn {
        table: String,
        from: String,
        to: String,
    },
    /// The column's type changes, from `from` to `sql_type`: the rows are
    /// converted by the `USING` `retype::using` chooses.
    AlterType {
        table: String,
        column: String,
        from: String,
        sql_type: String,
    },
    /// The column may now be NULL (`nullable`), or may not.
    SetNullable {
        table: String,
        column: String,
        nullable: bool,
    },
    /// The column's default changes, or goes (`None`).
    SetDefault {
        table: String,
        column: String,
        default: Option<String>,
    },
    /// The column becomes unique, by the constraint `name`.
    AddColumnUnique {
        table: String,
        column: String,
        name: String,
    },
    /// A constraint of the table goes: a uniqueness or a condition.
    DropConstraint { table: String, name: String },
    /// A constraint is renamed: a uniqueness, a condition, a key.
    RenameConstraint {
        table: String,
        from: String,
        to: String,
    },
    /// An index is renamed.
    RenameIndex { from: String, to: String },
    /// A foreign key on the column, with its index unless it is unindexed.
    AddForeignKey {
        table: String,
        column: String,
        references: ReferenceState,
    },
    /// A foreign key goes, with its index.
    DropForeignKey {
        table: String,
        column: String,
        name: String,
        index: String,
    },
    /// Columns become unique together.
    AddUnique { table: String, unique: UniqueState },
    /// An index is made.
    CreateIndex { table: String, index: IndexState },
    /// An index goes.
    DropIndex { name: String },
    /// A condition (`CHECK`) is added.
    AddCheck { table: String, check: CheckState },
}

impl Operation {
    /// The table the operation needs to exist in another domain, if it is
    /// a key to one.
    pub fn points_to(&self) -> Option<&str> {
        match self {
            Operation::AddForeignKey { references, .. } => Some(&references.table),
            _ => None,
        }
    }

    /// A few words, for the name of a migration and its comments.
    pub fn summary(&self) -> String {
        match self {
            Operation::CreateExtension(name) => format!("extension {name}"),
            Operation::CreateObject(object) => {
                format!("create {} {}", object.kind.to_lowercase(), object.name)
            }
            Operation::DropObject { kind, name } => format!("drop {} {name}", kind.to_lowercase()),
            Operation::DropUsedObject { kind, name } => {
                format!("drop {} {name} (used)", kind.to_lowercase())
            }
            Operation::CreateEnum(state) => format!("create type {}", state.name),
            Operation::DropEnum(name) => format!("drop type {name}"),
            Operation::AddEnumValue { name, value, .. } => format!("{name} adds {value}"),
            Operation::RenameEnumValue { name, from, to } => {
                format!("{name} renames {from} to {to}")
            }
            Operation::ReplaceEnum { name, .. } => format!("replace type {name}"),
            Operation::RetypeEnum { table, column, .. } => format!("retype {table}.{column}"),
            Operation::CreateTable(table) => format!("create {}", table.name),
            Operation::DropTable(table) => format!("drop {table}"),
            Operation::RenameTable { from, to } => format!("rename {from} to {to}"),
            Operation::AddColumn { table, column } => format!("add {table}.{}", column.name),
            Operation::DropColumn { table, column } => format!("drop {table}.{column}"),
            Operation::RenameColumn { table, from, to } => {
                format!("rename {table}.{from} to {to}")
            }
            Operation::AlterType { table, column, .. } => format!("retype {table}.{column}"),
            Operation::SetNullable { table, column, .. } => {
                format!("nullability of {table}.{column}")
            }
            Operation::SetDefault { table, column, .. } => format!("default of {table}.{column}"),
            Operation::AddColumnUnique { table, column, .. } => {
                format!("unique {table}.{column}")
            }
            Operation::DropConstraint { table, name } => format!("drop {table} {name}"),
            Operation::RenameConstraint { from, to, .. } | Operation::RenameIndex { from, to } => {
                format!("rename {from} to {to}")
            }
            Operation::AddForeignKey { table, column, .. } => format!("key {table}.{column}"),
            Operation::DropForeignKey { table, column, .. } => {
                format!("drop key {table}.{column}")
            }
            Operation::AddUnique { table, unique } => {
                format!("unique {table} ({})", unique.columns.join(", "))
            }
            Operation::CreateIndex { table, index } if index.sql.is_some() => {
                format!("index {table} {}", index.name)
            }
            Operation::CreateIndex { table, index } => {
                let unique = if index.unique { "unique " } else { "" };
                let columns = index.columns.join(", ");
                match &index.condition {
                    Some(condition) => {
                        format!("{unique}index {table} ({columns}) where {condition}")
                    }
                    None => format!("{unique}index {table} ({columns})"),
                }
            }
            Operation::DropIndex { name } => format!("drop index {name}"),
            Operation::AddCheck { table, check } => format!("check {table} {}", check.name),
        }
    }
}
