//! The uniqueness an input declares (`unique(..)`), asked of the database
//! before the write: an error on the fields, as a body's are, rather than
//! the constraint's.
//!
//! What is compared is what would be written, a value of the column's own
//! type: a body's text is no date to PostgreSQL, nor a form's `7` a number.

use zeste_query::{Expr, Value};

use super::{Input, UniqueSet};
use crate::auth::Ctx;
use crate::error::{ApiError, FieldErrors};

/// Adds the errors of the unique sets that `input` would break: on the
/// field of a set of one, on the whole for several. `current` is the
/// object changed, none for a creation.
pub(super) async fn errors<I: Input>(
    ctx: &Ctx,
    input: &I,
    current: Option<Value>,
    errors: &mut FieldErrors,
) -> Result<(), ApiError> {
    let sets = I::unique_sets();
    if sets.is_empty() {
        return Ok(());
    }
    let values = match current {
        Some(_) => input.update().values().to_vec(),
        None => input.insert().values().to_vec(),
    };
    for set in sets {
        let Some(search) = Search::of(&set, &values, current.as_ref()) else {
            continue;
        };
        let found: Vec<(i64,)> = ctx.db.query_sql(&search.sql(&set), &search.params).await?;
        if found.is_empty() {
            continue;
        }
        match set.fields.as_slice() {
            [(field, _)] => errors.add(field, crate::Msg::Unique),
            fields => {
                let names: Vec<&str> = fields.iter().map(|(field, _)| *field).collect();
                let fields = names.join(", ");
                errors.add("non_field_errors", crate::Msg::UniqueSet { fields })
            }
        };
    }
    Ok(())
}

/// The search of another row (`o`) with the values of a set.
struct Search {
    conditions: Vec<String>,
    params: Vec<Value>,
    /// Some values are the changed object's own (`cur`).
    changes: bool,
}

impl Search {
    /// The search for `set`, with what is written (`values`); none when
    /// there is nothing to ask.
    ///
    /// As SQL's own unique constraints, and DRF's validators: a null is
    /// equal to nothing, so a set with one is not checked. A field that is
    /// not written keeps the object's value; for a creation its value is
    /// the database's default, and the set is left to its constraint.
    fn of(
        set: &UniqueSet,
        values: &[(zeste_query::PathRef, Expr)],
        current: Option<&Value>,
    ) -> Option<Search> {
        let mut search = Search {
            conditions: Vec::new(),
            params: Vec::new(),
            changes: current.is_some(),
        };
        for (_, column) in &set.fields {
            let name = quoted(column);
            match values.iter().find(|(written, _)| written.col == *column) {
                // JSON has no equality an index could hold.
                Some((_, Expr::Lit(Value::Null | Value::Json(_)))) => return None,
                Some((_, Expr::Lit(value))) => {
                    search.params.push(value.clone());
                    let at = search.params.len();
                    search.conditions.push(format!("o.{name} = ${at}"));
                }
                Some(_) => return None,
                None if search.changes => {
                    search.conditions.push(format!("o.{name} = cur.{name}"));
                }
                None => return None,
            }
        }
        // Nothing of the set changes: it is as unique as it was.
        if search.params.is_empty() {
            return None;
        }
        if let Some(id) = current {
            search.params.push(id.clone());
            let (pk, at) = (quoted(set.pk), search.params.len());
            let another = format!("cur.{pk} = ${at} AND o.{pk} <> cur.{pk}");
            search.conditions.push(another);
        }
        Some(search)
    }

    fn sql(&self, set: &UniqueSet) -> String {
        let table = quoted(set.table);
        let current = match self.changes {
            true => format!(", {table} AS cur"),
            false => String::new(),
        };
        format!(
            "SELECT 1::bigint FROM {table} AS o{current} WHERE {} LIMIT 1",
            self.conditions.join(" AND ")
        )
    }
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', ""))
}
