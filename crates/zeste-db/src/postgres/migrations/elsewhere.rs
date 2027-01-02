//! What `zeste check` asks of the models of another crate's table
//! ([`Domain::elsewhere`]): that the application has that table, in the
//! same database, and in it each of the model's columns, of the same type.

use zeste_query::{ColumnDef, Table};

use super::Domain;

/// The models `elsewhere` that are not what the application's table of
/// their name is. A materialized view is there, its columns unknown.
pub fn misplaced(domains: &[Domain]) -> Vec<String> {
    let mut out = Vec::new();
    for domain in domains {
        for model in &domain.elsewhere {
            let mut say = |what: String| {
                out.push(format!(
                    "{}: the model `elsewhere` of {} {what}",
                    domain.name, model.name
                ));
            };
            match table(domains, model.name) {
                Some(table) => differences(model, table).into_iter().for_each(&mut say),
                None if is_view(domains, model.name) => {}
                None => say("reads a table no model of the application has".to_owned()),
            }
        }
    }
    out
}

fn table<'a>(domains: &'a [Domain], name: &str) -> Option<&'a Table> {
    let mut tables = domains.iter().flat_map(|domain| &domain.tables);
    tables.find(|table| table.name == name)
}

fn is_view(domains: &[Domain], name: &str) -> bool {
    let mut objects = domains.iter().flat_map(|domain| &domain.objects);
    objects.any(|object| object.name == name && object.kind.ends_with("VIEW"))
}

/// What the model says that the table is not.
fn differences(model: &Table, table: &Table) -> Vec<String> {
    let mut out = Vec::new();
    if model.database != table.database {
        out.push(format!(
            "is in the database {}, and the table in {}",
            model.database, table.database
        ));
    }
    if model.primary_key != table.primary_key {
        out.push(format!(
            "has the key {}, and the table {}",
            model.primary_key, table.primary_key
        ));
    }
    for column in model.columns {
        match table.columns.iter().find(|c| c.name == column.name) {
            Some(there) => out.extend(column_difference(column, there)),
            None => out.push(format!(
                "has a column {}, which the table has not",
                column.name
            )),
        }
    }
    out
}

fn column_difference(column: &ColumnDef, there: &ColumnDef) -> Option<String> {
    let name = column.name;
    if !column.sql_type.eq_ignore_ascii_case(there.sql_type) {
        return Some(format!(
            "has {name} of type {}, and the table {}",
            column.sql_type, there.sql_type
        ));
    }
    (there.nullable && !column.nullable)
        .then(|| format!("has {name} never null, and the table lets it be: write an `Option`"))
}
