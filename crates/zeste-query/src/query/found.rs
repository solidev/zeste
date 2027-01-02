//! [`Query::found_first`]: the rows a filter keeps found first, then
//! ordered and cut, for a page PostgreSQL would look for by walking the
//! index of its order.

use super::{Query, Select, Source};

/// The rows found of `found`, read by the query that orders them: its CTE.
#[derive(Debug, Clone)]
pub(crate) struct Found {
    /// The table whose columns they hold.
    pub(crate) table: &'static str,
    pub(crate) select: Box<Select>,
}

impl<M, Out> Query<M, Out> {
    /// Finds every row the filters keep, then orders them and cuts the
    /// page:
    ///
    /// ```sql
    /// WITH found AS MATERIALIZED (SELECT … WHERE …)
    /// SELECT … FROM found ORDER BY … LIMIT 20
    /// ```
    ///
    /// The same rows in the same order, by another plan. For `WHERE …
    /// ORDER BY id LIMIT 20`, PostgreSQL may walk the index of `id` until
    /// twenty rows match, believing them spread evenly: when they are few,
    /// or all at the end, it reads the whole table. Found first, they are
    /// read by the filters' own indexes, then sorted, all of them: slower
    /// when the filters keep millions of rows. `db.within(..)` tells one
    /// case from the other, and a resource's `walk` does both.
    ///
    /// It changes a query that has filters, an order and a limit. Any
    /// other is left as it is, as is one that is grouped, locks its rows
    /// or has a join written by hand.
    pub fn found_first(mut self) -> Self {
        self.select.found_first = true;
        self
    }
}

impl Select {
    /// Whether it keeps some rows only: what an index of its order could
    /// be walked for.
    #[doc(hidden)]
    pub fn is_filtered(&self) -> bool {
        !self.filters.is_empty()
    }

    /// The query in two, when it asks for its rows first
    /// ([`Query::found_first`]) and has a page to cut: the one that finds
    /// the rows (its filters, and the extra values they may read), as the
    /// source of the one that orders them.
    pub(crate) fn split(&self) -> Option<Select> {
        let table = match &self.source {
            Source::Table(table) | Source::Union { table, .. } => *table,
            _ => return None,
        };
        let whole = !self.group_by.is_empty() || self.lock.is_some() || !self.joins.is_empty();
        let page = self.is_filtered() && !self.order.is_empty() && self.limit.is_some();
        if !self.found_first || whole || !page {
            return None;
        }
        let mut found = Select::from_source(self.source.clone(), self.default_columns);
        found.filters.clone_from(&self.filters);
        found.extras.clone_from(&self.extras);
        let mut outer = self.clone();
        outer.found_first = false;
        outer.filters.clear();
        for (_, value) in &mut outer.extras {
            *value = None;
        }
        outer.source = Source::Found(Found {
            table,
            select: Box::new(found),
        });
        Some(outer)
    }
}

#[cfg(test)]
mod tests;
