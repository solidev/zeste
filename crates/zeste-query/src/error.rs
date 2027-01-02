//! Resolution errors: a malformed query is rejected at render time, with a
//! message that says what to write instead.

use std::fmt;

/// Why a query cannot be rendered: a mistake that compiles, said in words
/// before the database is asked.
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// A path starts from a table that is neither the query's nor that of
    /// a query around it.
    RootMismatch {
        /// The path, dotted.
        column: String,
        /// The table it starts from.
        path_root: &'static str,
        /// The table of the query.
        scope_root: String,
    },
    /// `.outer()` used in a query that has no enclosing query.
    NoOuterScope {
        /// The path, dotted.
        column: String,
    },
    /// A multi-valued path used where it would duplicate rows.
    MultiValued {
        /// The relation to many.
        relation: &'static str,
    },
    /// Anything else a query cannot say, in words.
    Unsupported(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::RootMismatch {
                column,
                path_root,
                scope_root,
            } => write!(
                f,
                "the path to `{column}` starts from `{path_root}` but the query is on \
                 `{scope_root}`, and no query around it is on `{path_root}`"
            ),
            Error::NoOuterScope { column } => write!(
                f,
                "`{column}.outer()` used outside a subquery: no enclosing query"
            ),
            Error::MultiValued { relation } => write!(
                f,
                "the multi-valued relation `{relation}` cannot be joined here (duplicated \
                 rows); filter with `any(..)`, or batch-load"
            ),
            Error::Unsupported(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for Error {}
