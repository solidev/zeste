//! `ON CONFLICT …` of an insert, one row's or many's.

use super::Renderer;
use crate::error::Error;
use crate::expr::Expr;
use crate::query::{OnConflict, Set, Target};

impl Renderer<'_> {
    /// `ON CONFLICT (a, b) WHERE … DO UPDATE SET …`, or `DO NOTHING`.
    pub(super) fn on_conflict(
        &mut self,
        table: &'static str,
        conflict: &OnConflict,
    ) -> Result<String, Error> {
        Ok(match conflict {
            OnConflict::Nothing(None) => "ON CONFLICT DO NOTHING".to_owned(),
            OnConflict::Nothing(Some(target)) => {
                format!("ON CONFLICT {} DO NOTHING", self.target(target))
            }
            OnConflict::Update(target, sets) => {
                let mut written = Vec::new();
                for set in sets {
                    written.push(self.set(table, set)?);
                }
                format!(
                    "ON CONFLICT {} DO UPDATE\nSET {}",
                    self.target(target),
                    written.join(", ")
                )
            }
        })
    }

    /// `(a, b)`, then the condition of a partial index.
    fn target(&self, target: &Target) -> String {
        let columns: Vec<String> = target.columns.iter().map(|c| self.q(c)).collect();
        match target.condition {
            Some(condition) => format!("({}) WHERE {condition}", columns.join(", ")),
            None => format!("({})", columns.join(", ")),
        }
    }

    /// One column set: to a literal, or to the row's excluded value.
    fn set(&mut self, table: &'static str, set: &Set) -> Result<String, Error> {
        match set {
            Set::Excluded(column) => Ok(format!("{0} = EXCLUDED.{0}", self.q(column))),
            Set::To(column, value) => {
                if column.root != table || !column.hops.is_empty() {
                    return Err(Error::Unsupported(format!(
                        "`{}` is not a column of `{table}`: an upsert only sets its own columns",
                        column.dotted()
                    )));
                }
                if !matches!(value, Expr::Lit(_)) {
                    return Err(Error::Unsupported(format!(
                        "upsert into `{table}`: the value of `{}` must be a literal",
                        column.col
                    )));
                }
                let value = self.expr(value)?;
                Ok(format!("{} = {value}", self.q(column.col)))
            }
        }
    }
}

#[cfg(test)]
mod tests;
