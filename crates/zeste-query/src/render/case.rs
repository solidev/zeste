//! The conditional values, the filtered aggregates and the window
//! functions: `CASE WHEN …
//! THEN … ELSE … END`, `COUNT(*) FILTER (WHERE …)`, `rank() OVER (…)`.
//! Their conditions are
//! desugared like a filter's (a relation to many is an `EXISTS`), but
//! never make a join `INNER`: they filter no row of the query.

use super::{Renderer, desugar, lost_scope};
use crate::error::Error;
use crate::expr::{Cond, Expr};

impl Renderer<'_> {
    /// A condition of a branch or of a filter, in the current scope.
    fn inner_cond(&mut self, cond: &Cond) -> Result<String, Error> {
        let root = self.scopes.last().ok_or_else(lost_scope)?.root;
        let cond = desugar(cond.clone(), root)?;
        self.cond(&cond, true)
    }

    /// `CASE WHEN c THEN v … [ELSE d] END`.
    pub(super) fn case(
        &mut self,
        whens: &[(Cond, Expr)],
        default: Option<&Expr>,
    ) -> Result<String, Error> {
        let mut out = String::from("CASE");
        for (cond, value) in whens {
            let cond = self.inner_cond(cond)?;
            let value = self.expr(value)?;
            out.push_str(&format!(" WHEN {cond} THEN {value}"));
        }
        if let Some(default) = default {
            out.push_str(&format!(" ELSE {}", self.expr(default)?));
        }
        out.push_str(" END");
        Ok(out)
    }

    /// `call FILTER (WHERE cond)`.
    pub(super) fn filtered(&mut self, call: &Expr, cond: &Cond) -> Result<String, Error> {
        let call = self.expr(call)?;
        let cond = self.inner_cond(cond)?;
        Ok(format!("{call} FILTER (WHERE {cond})"))
    }

    /// `call OVER (PARTITION BY … ORDER BY …)`.
    pub(super) fn over(
        &mut self,
        call: &Expr,
        partition: &[Expr],
        order: &[crate::path::OrderItem],
    ) -> Result<String, Error> {
        let call = self.expr(call)?;
        let mut parts = Vec::new();
        if !partition.is_empty() {
            let mut keys = Vec::new();
            for key in partition {
                keys.push(self.expr(key)?);
            }
            parts.push(format!("PARTITION BY {}", keys.join(", ")));
        }
        if !order.is_empty() {
            let mut terms = Vec::new();
            for item in order {
                let mut term = self.expr(&item.expr)?;
                if item.desc {
                    term.push_str(" DESC");
                }
                match item.nulls_first {
                    Some(true) => term.push_str(" NULLS FIRST"),
                    Some(false) => term.push_str(" NULLS LAST"),
                    None => {}
                }
                terms.push(term);
            }
            parts.push(format!("ORDER BY {}", terms.join(", ")));
        }
        Ok(format!("{call} OVER ({})", parts.join(" ")))
    }
}
