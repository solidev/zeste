//! A database as a [`State`]: what its tables are, every name kept, read
//! from the catalogue alone.
//!
//! It is the other side of [`State::of`]: what models describe, and what a
//! database has, as the same value. Two databases can be compared with it
//! (the one a project's migrations build and the one they describe), and a
//! database can be turned into models (`zeste inspect`).
//!
//! What a model cannot say is not left out silently: each such thing is a
//! [`Problem`] of its table. A table with a problem cannot be modelled
//! until zeste can say it.
//!
//! [`Db::inspect`] runs the catalog's queries (`catalog.rs`), reads each
//! table's state from their rows (`table.rs`), then what the schema has
//! besides tables (`objects.rs`). [`differences`] compares two states.

mod catalog;
mod differences;
mod objects;
mod table;
#[cfg(test)]
mod tests;

pub use differences::differences;

use zeste_query::Value;

use super::Db;
use super::migrations::State;
use crate::Error;

/// Something a table has that a model cannot say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The table that has it.
    pub table: String,
    /// What it is, in words.
    pub what: String,
}

/// What [`Db::inspect`] found.
#[derive(Debug, Clone, Default)]
pub struct Inspected {
    /// The tables that can be modelled or not (see `problems`), the
    /// extensions installed and the objects of the schema.
    pub state: State,
    /// The tables that cannot be modelled, with why.
    pub problems: Vec<Problem>,
    /// The tables left out by themselves, with why: those of an extension.
    pub left_out: Vec<(String, String)>,
    /// What the schema has besides tables and is not modelled: views,
    /// functions, triggers, the sequences columns take their values from.
    /// Said, not refused.
    pub notes: Vec<String>,
    /// The columns' comments (`COMMENT ON COLUMN`, Django's `db_comment`),
    /// by table and column: what a model's field documents.
    pub comments: std::collections::BTreeMap<(String, String), String>,
}

impl Inspected {
    /// The problems of one table.
    pub fn problems_of(&self, table: &str) -> Vec<&Problem> {
        self.problems.iter().filter(|p| p.table == table).collect()
    }
}

fn quote(ident: &str) -> String {
    format!("\"{}\"", ident.replace('"', "\"\""))
}

fn split(list: &str) -> Vec<String> {
    match list.is_empty() {
        true => Vec::new(),
        false => list.split(',').map(str::to_owned).collect(),
    }
}

/// What follows `ON <table>` in an index's definition: `USING btree (…)`.
fn index_sql(definition: &str) -> String {
    match definition.find(" USING ") {
        Some(at) => definition[at + 1..].to_owned(),
        None => definition.to_owned(),
    }
}

/// The condition of `CHECK (…)`, as the derive's `sql` holds it.
fn check_sql(definition: &str) -> Option<String> {
    let inner = definition.strip_prefix("CHECK (")?;
    let inner = inner.strip_suffix(')')?;
    Some(inner.to_owned())
}

struct Constraint {
    table: String,
    name: String,
    kind: String,
    columns: Vec<String>,
    target: String,
    target_columns: Vec<String>,
    on_delete: String,
    on_update: String,
    deferrable: bool,
    deferred: bool,
    definition: String,
}

struct Index {
    table: String,
    name: String,
    unique: bool,
    primary: bool,
    columns: Vec<String>,
    plain: bool,
    owned: bool,
    definition: String,
    /// The condition of a partial index (`pg_get_expr(indpred)`).
    condition: Option<String>,
}

impl Db {
    /// Reads the tables of `schema` into a [`State`], with what cannot be
    /// modelled of them. Only the catalogue is read: a replica will do.
    pub async fn inspect(&self, schema: &str) -> Result<Inspected, Error> {
        let at = [Value::Text(schema.to_owned())];
        let mut out = Inspected::default();
        let names = catalog::tables(self, &at, &mut out).await?;
        let columns = catalog::columns(self, &at).await?;
        let constraints = catalog::constraints(self, &at).await?;
        let mut indexes = catalog::indexes(self, &at).await?;
        for table in &names {
            let state = table::read(table, &columns, &constraints, &mut indexes, &mut out)?;
            out.state.tables.push(state);
        }
        out.state.extensions = objects::extensions(self).await?;
        objects::enums(self, &at, &mut out.state).await?;
        objects::configurations(self, &at, &mut out.state).await?;
        objects::functions(self, schema, &at, &mut out.state).await?;
        out.notes.extend(objects::others(self, &at).await?);
        Ok(out)
    }
}
