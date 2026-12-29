//! The check of an application's whole schema.
//!
//! A relation between models of two crates is partly written with names:
//! the table a key points to, the column of a key held by another model.
//! No crate can check them, since each sees one side. Put together, the
//! application's tables can be checked against each other, and that is
//! what [`lint`] does. An application runs it in a test.
//!
//! [`Problem`] and [`lint`] are here; each rule is a function of
//! `rules.rs`, and what a problem says is in `display.rs`.

mod display;
mod rules;

use crate::meta::Table;
use crate::relation::Relation;

/// Something in the schema that does not hold together.
///
/// A variant's fields are named for what they hold: `table` and `column`
/// where the problem is, `target` (and `target_column`) what a key points
/// to, `first` and `second` the two that clash.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(
    missing_docs,
    reason = "the fields are named for what they hold, said once above"
)]
pub enum Problem {
    /// A key points to a table no model of the application has.
    UnknownTable {
        table: &'static str,
        column: &'static str,
        target: &'static str,
        by_table: bool,
    },
    /// A key points to a column its target does not have.
    UnknownColumn {
        table: &'static str,
        column: &'static str,
        target: &'static str,
        target_column: &'static str,
    },
    /// A key is declared by the name of its table, and no relation the
    /// application lists follows it: it cannot be followed.
    NoRelation {
        table: &'static str,
        column: &'static str,
        target: &'static str,
    },
    /// A key is followed by two relations declared apart.
    FollowedTwice {
        table: &'static str,
        column: &'static str,
        first: &'static str,
        second: &'static str,
    },
    /// A key says `unfollowed`, and a relation follows it.
    FollowedUnfollowed {
        table: &'static str,
        column: &'static str,
        relation: &'static str,
    },
    /// A relation listed by the application follows a key its schema
    /// does not have.
    RelationKey {
        relation: &'static str,
        why: &'static str,
    },
    /// A key said to point outside the application points to a table one
    /// of its models has.
    NotExternal {
        table: &'static str,
        column: &'static str,
        target: &'static str,
    },
    /// A reverse relation names a table that is not there, a column that
    /// table does not have, or a column that does not point back.
    Reverse {
        table: &'static str,
        name: &'static str,
        other: &'static str,
        column: &'static str,
        why: &'static str,
    },
    /// A key's SQL type is not the type of the key it points to.
    KeyType {
        table: &'static str,
        column: &'static str,
        sql_type: &'static str,
        target: &'static str,
        target_column: &'static str,
        target_type: &'static str,
    },
    /// A column of typed keys (`zeste::table_key!("…")`, a model's key
    /// alias) holds the keys of another table than the one it points to,
    /// or of a table no model has.
    KeyTable {
        table: &'static str,
        column: &'static str,
        /// The table its type names, when a model has it.
        holds: Option<&'static str>,
        /// The table it points to, when it is a key.
        target: Option<&'static str>,
    },
    /// A link table declared by two `#[m2m(..)]`: each would make it.
    LinkTwice {
        link: &'static str,
        first: &'static str,
        second: &'static str,
    },
    /// Two models have the same prefix: their keys could not be told apart.
    PrefixTwice {
        prefix: &'static str,
        first: &'static str,
        second: &'static str,
    },
    /// A key declared by its table does not send the prefix of the model
    /// it points to.
    KeyPrefix {
        table: &'static str,
        column: &'static str,
        target: &'static str,
        prefix: Option<&'static str>,
        target_prefix: Option<&'static str>,
    },
}

/// Checks the tables of an application against each other, with the
/// relations it lists apart from its models. Empty when every key and
/// every relation written with a name names something that is there, and
/// every key declared by its table is followed once, or said `unfollowed`.
pub fn lint(tables: &[Table], relations: &[Relation]) -> Vec<Problem> {
    let mut problems = Vec::new();
    for table in tables {
        rules::keys(table, tables, relations, &mut problems);
        rules::reverses(table, tables, &mut problems);
    }
    rules::relations_listed(tables, relations, &mut problems);
    rules::key_types(tables, &mut problems);
    rules::key_tables(tables, &mut problems);
    rules::links_once(tables, &mut problems);
    rules::prefixes_once(tables, &mut problems);
    rules::key_prefixes(tables, &mut problems);
    problems
}
