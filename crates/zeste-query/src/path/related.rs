//! [`Related`]: a path through a multi-valued relation (a reverse foreign
//! key, a many-to-many), whose conditions become `EXISTS` and whose
//! aggregates are computed over the related rows.

use super::{Averaged, Null, Operand, Prefix, Summable, Typed};
use crate::expr::Cond;

/// The rows at the end of a relation, all of them or those matching a
/// condition, to aggregate for each row of the query:
/// `Family::products().rows().count()`,
/// `Family::prices().filter(|p| p.date().ge(start)).avg(|p| p.price())`.
/// A closure gives a column or any expression of the related row
/// (`|w| func::case().when(w.kind().eq("seats"), w.capacity()).default(0)`).
///
/// Each aggregate is usable as a selected value, in a filter and to order
/// by, and several of them on the same query do not multiply each other's
/// rows. `P` is the model's path type, from which the closures write the
/// column aggregated.
///
/// There are two ways to compute them, with the same result:
///
/// - by default, a correlated sub-query per row: the right one when few
///   rows are read (a page, a filtered list), each served by an index;
/// - [`Related::grouped`]: one grouped query over the related table,
///   joined to the query. The right one when the aggregate is needed for
///   most rows: a filter or an ordering on it over a whole table. The
///   aggregates of one grouped relation are computed in the same pass.
#[derive(Debug, Clone)]
pub struct Related<P> {
    prefix: Prefix,
    row: P,
    filter: Option<Cond>,
    grouped: bool,
}

impl<P> Related<P> {
    /// `prefix` leads to the rows; `row` is the path type of their model,
    /// rooted at it. The `Model` derive calls this.
    pub fn new(prefix: Prefix, row: P, filter: Option<Cond>) -> Self {
        Related {
            prefix,
            row,
            filter,
            grouped: false,
        }
    }

    /// Computes the aggregates for every row at once: a grouped query on
    /// the related table (`GROUP BY` its foreign key), joined to the query.
    /// Only for a relation to many (a reverse relation or a many-to-many
    /// one), directly on the model queried.
    pub fn grouped(mut self) -> Self {
        self.grouped = true;
        self
    }

    /// Keeps the rows that also match this condition.
    pub fn filter(mut self, f: impl FnOnce(&P) -> Cond) -> Self {
        let cond = f(&self.row);
        self.filter = Some(match self.filter.take() {
            Some(first) => first & cond,
            None => cond,
        });
        self
    }

    fn aggregate<T, U>(
        &self,
        func: &'static str,
        value: impl Operand<T>,
        cast: Option<&'static str>,
    ) -> Typed<U, Null> {
        self.prefix
            .aggregate_as::<U>(
                func,
                Some(value.into_expr()),
                self.filter.clone(),
                cast,
                self.grouped,
            )
            .nullable()
    }

    /// How many rows.
    pub fn count(&self) -> Typed<i64> {
        self.prefix
            .aggregate_as("COUNT", None, self.filter.clone(), None, self.grouped)
    }

    /// The average of a column, null without rows.
    pub fn avg<T: Averaged, V: Operand<T>>(&self, f: impl FnOnce(&P) -> V) -> Typed<T::Avg, Null> {
        self.aggregate("AVG", f(&self.row), Some(T::CAST))
    }

    /// The sum of a column, null without rows.
    pub fn sum<T: Summable, V: Operand<T>>(&self, f: impl FnOnce(&P) -> V) -> Typed<T::Sum, Null> {
        self.aggregate("SUM", f(&self.row), Some(T::CAST))
    }

    /// The smallest value of a column, null without rows.
    pub fn min<T, V: Operand<T>>(&self, f: impl FnOnce(&P) -> V) -> Typed<T, Null> {
        self.aggregate("MIN", f(&self.row), None)
    }

    /// The largest value of a column, null without rows.
    pub fn max<T, V: Operand<T>>(&self, f: impl FnOnce(&P) -> V) -> Typed<T, Null> {
        self.aggregate("MAX", f(&self.row), None)
    }

    /// The standard deviation of a column over the rows as a whole
    /// population (Django's `StdDev`), null without rows.
    pub fn std_dev<T, V: Operand<T>>(&self, f: impl FnOnce(&P) -> V) -> Typed<f64, Null> {
        self.aggregate("STDDEV_POP", f(&self.row), Some("double precision"))
    }

    /// The standard deviation of a column, the rows being a sample: null
    /// under two rows.
    pub fn std_dev_sample<T, V: Operand<T>>(&self, f: impl FnOnce(&P) -> V) -> Typed<f64, Null> {
        self.aggregate("STDDEV_SAMP", f(&self.row), Some("double precision"))
    }
}
