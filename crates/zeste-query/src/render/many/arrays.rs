//! One column of many rows as one parameter: `unnest($1::bigint[], …)`,
//! and the column as it is read from the unnested rows.
//!
//! An array is cast to its column's type without its modifier
//! (`character varying[]`, not `character varying(20)[]`), so that a
//! value too long is refused when it is written, as a single insert's
//! is, rather than cut by the cast. An array column's rows are texts
//! (`literal.rs`), cast back each.

use super::super::Renderer;
use super::literal::literal;
use crate::error::Error;
use crate::query::ArrayColumn;
use crate::value::Value;

impl Renderer<'_> {
    /// `unnest($1::type[], $2::text[], …)`, a parameter per column.
    pub(super) fn unnest(&mut self, columns: &[ArrayColumn]) -> Result<String, Error> {
        let mut arrays = Vec::new();
        for column in columns {
            let (values, cast) = match is_array(column.sql_type) {
                true => {
                    let texts = column
                        .values
                        .iter()
                        .map(literal)
                        .collect::<Result<_, _>>()?;
                    (texts, "text[]".to_owned())
                }
                false => (
                    column.values.clone(),
                    format!("{}[]", unmodified(column.sql_type)),
                ),
            };
            self.params.push(Value::Array(values));
            arrays.push(format!("{}::{cast}", self.d.placeholder(self.params.len())));
        }
        Ok(format!("unnest({})", arrays.join(", ")))
    }

    /// `u."column"`, an array column's text cast back.
    pub(super) fn unnested(&self, column: &ArrayColumn) -> String {
        let read = format!("u.{}", self.q(column.name));
        match is_array(column.sql_type) {
            true => format!("{read}::{}", unmodified(column.sql_type)),
            false => read,
        }
    }
}

/// An array type: `text[]`, `character varying(40)[]`.
fn is_array(sql_type: &str) -> bool {
    sql_type.trim_end().ends_with("[]")
}

/// The type without its modifiers: `geometry(Point,4326)` is `geometry`,
/// `character varying(40)[]` is `character varying[]`.
pub(super) fn unmodified(sql_type: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in sql_type.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}
