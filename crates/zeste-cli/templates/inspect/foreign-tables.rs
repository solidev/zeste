//! The foreign tables: the tables of the database that no model describes
//! and that a deletion of the models' rows reaches, with their keys
//! (`Table::foreign`). Written by `zeste inspect --apply`, from
//! {from}:
//! generated, rewritten whole by the next apply, not to be edited.
//!
//! The application gives them (`Application::foreign_tables`): a
//! deletion cascades into them, empties their keys, or is refused by
//! them, as the old application's would. Never migrated; `dbcheck`
//! checks that they and their keys exist.
//!
//! What they do on a deletion besides (the old application's delete
//! hooks or signals) is not here: it is not done.

use zeste::schema::{{ColumnDef, OnDelete, Table}};

/// {count} tables.
pub static TABLES: &[Table] = &[
{tables}];

/// The tables, for `Application::foreign_tables`.
pub fn tables() -> Vec<Table> {{
    TABLES.to_vec()
}}
