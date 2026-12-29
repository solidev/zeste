//! The PostgreSQL dialect: `$1` placeholders; the quoting, literals and
//! operators are the [`Dialect`] trait's defaults, which are PostgreSQL's.

use super::Dialect;

/// PostgreSQL: `$1` placeholders, double-quoted names.
#[derive(Debug, Clone, Copy, Default)]
pub struct Postgres;

impl Dialect for Postgres {
    fn name(&self) -> &'static str {
        "postgres"
    }

    fn placeholder(&self, index: usize) -> String {
        format!("${index}")
    }
}
