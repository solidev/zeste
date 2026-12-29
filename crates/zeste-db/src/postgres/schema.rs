//! The schema of the models, on PostgreSQL: the DDL that creates it, and the
//! comparison of the models with an existing database.
//!
//! The comparison is the tool of a transition: while another application
//! (Django) still owns the tables, it tells whether the Rust models describe
//! them faithfully.
//!
//! Its parts: `ddl.rs` (the `CREATE TABLE`s), `check.rs` and
//! `constraints.rs` (a database compared with the models), `difference.rs`
//! (what they find, in words), `plan.rs` (the statements that bring the
//! database closer to the models).

mod check;
mod constraints;
mod ddl;
mod difference;
mod enums;
mod json_check;
mod plan;

pub use ddl::ddl;
pub use difference::{Difference, NotChoices};
pub use json_check::NotJson;
pub use plan::{Care, Change, migration};

use zeste_query::Value;

use super::Db;
use crate::Error;

fn quote(ident: &str) -> String {
    format!("\"{}\"", ident.replace('"', "\"\""))
}

impl Db {
    /// The columns of a table as the database has them: name, type in
    /// PostgreSQL's canonical spelling, and NOT NULL.
    async fn columns_of(&self, table: &str) -> Result<Vec<(String, String, bool)>, Error> {
        self.query_sql(
            "SELECT a.attname::text, format_type(a.atttypid, a.atttypmod), a.attnotnull \
             FROM pg_attribute a \
             WHERE a.attrelid = to_regclass($1) AND a.attnum > 0 AND NOT a.attisdropped \
             ORDER BY a.attnum",
            &[Value::Text(quote(table))],
        )
        .await
    }
}
