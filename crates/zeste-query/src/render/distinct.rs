//! `DISTINCT ON (…)` and the order it needs: PostgreSQL keeps the first
//! row of each value of the keys in the query's order, and refuses an
//! order that does not start with them ("SELECT DISTINCT ON expressions
//! must match initial ORDER BY expressions"). zeste says it in its words
//! before the server does, and orders a query that has no order by the
//! keys.

use super::{Mode, Renderer};
use crate::error::Error;
use crate::path::OrderItem;
use crate::query::Select;

impl Renderer<'_> {
    /// `DISTINCT ON (…) ` (empty without keys) and the `ORDER BY`'s items.
    pub(super) fn distinct_on(
        &mut self,
        sel: &Select,
        mode: Mode,
    ) -> Result<(String, Vec<String>), Error> {
        if sel.distinct_on.is_empty() || mode == Mode::Exists {
            return Ok((String::new(), self.order(sel, mode)?));
        }
        let keys: Vec<String> = sel.distinct_on.iter().map(|k| format!("{k:?}")).collect();
        let order = match sel.order.is_empty() {
            true => {
                let mut sel = sel.clone();
                sel.order = sel
                    .distinct_on
                    .iter()
                    .cloned()
                    .map(|key| OrderItem::new(key, false, true))
                    .collect();
                self.order(&sel, mode)?
            }
            false => {
                let first: Vec<String> = sel
                    .order
                    .iter()
                    .take(keys.len())
                    .map(|item| format!("{:?}", item.expr))
                    .collect();
                if first.len() < keys.len() || !keys.iter().all(|k| first.contains(k)) {
                    return Err(Error::Unsupported(format!(
                        "`distinct_on` keeps the first row of each value of its {} key(s) in the \
                         query's order: the order starts with the same key(s), in any order and \
                         direction (`order_by([..key.asc(), then the rest])`)",
                        keys.len()
                    )));
                }
                self.order(sel, mode)?
            }
        };
        let mut rendered = Vec::new();
        for key in &sel.distinct_on {
            rendered.push(self.expr(key)?);
        }
        Ok((format!("DISTINCT ON ({}) ", rendered.join(", ")), order))
    }
}
