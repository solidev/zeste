//! `GROUP BY`, `HAVING` and `ORDER BY`. A key of a grouped query that is
//! also selected is written by its position (`GROUP BY 1`, `ORDER BY 2
//! DESC`): written again, an expression that holds a parameter would
//! hold another one (`$2` where the column has `$1`), and PostgreSQL
//! would not see that the selected column is the key.

use super::{Mode, Renderer};
use crate::error::Error;
use crate::expr::{Cond, Expr};
use crate::query::Select;

/// The position (from 1) of a selected column that is `expr`, when the
/// columns written are those the query selects (not `1` under `EXISTS`,
/// not the model's).
fn position(sel: &Select, mode: Mode, expr: &Expr) -> Option<usize> {
    if mode == Mode::Exists || sel.group_by.is_empty() {
        return None;
    }
    // Two expressions built the same way are the same: their debug form
    // holds every part of them (columns, hops, values, templates).
    let wanted = format!("{expr:?}");
    sel.columns
        .iter()
        .position(|item| format!("{:?}", item.expr) == wanted)
        .map(|at| at + 1)
}

impl Renderer<'_> {
    /// `GROUP BY` and `HAVING`.
    pub(super) fn grouping(
        &mut self,
        sel: &Select,
        mode: Mode,
    ) -> Result<(Vec<String>, Option<String>), Error> {
        let mut group_by = Vec::new();
        for key in &sel.group_by {
            group_by.push(match position(sel, mode, key) {
                Some(at) => at.to_string(),
                None => self.expr(key)?,
            });
        }
        let having = match sel.having.as_slice() {
            [] => None,
            [cond] => Some(self.cond(cond, true)?),
            conds => Some(self.cond(&Cond::And(conds.to_vec()), true)?),
        };
        Ok((group_by, having))
    }

    /// `ORDER BY`'s items.
    pub(super) fn order(&mut self, sel: &Select, mode: Mode) -> Result<Vec<String>, Error> {
        let mut order = Vec::new();
        for item in &sel.order {
            let expr = match position(sel, mode, &item.expr) {
                Some(at) => at.to_string(),
                None => self.expr(&item.expr)?,
            };
            let expr = if item.desc {
                format!("{expr} DESC")
            } else {
                expr
            };
            order.push(match item.nulls_first {
                Some(true) => format!("{expr} NULLS FIRST"),
                Some(false) => format!("{expr} NULLS LAST"),
                None => expr,
            });
        }
        Ok(order)
    }
}

#[cfg(test)]
mod tests;
