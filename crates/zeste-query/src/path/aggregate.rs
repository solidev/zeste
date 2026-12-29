//! [`Aggregate`]: what the aggregates of [`func`](crate::func) give (a
//! `COUNT`, a `SUM`…), an expression like a [`Typed`] that also takes a
//! filter (`func::count().filter(cond)`: `COUNT(*) FILTER (WHERE …)`).

use std::marker::PhantomData;

use super::{Nullity, Typed};
use crate::expr::{Cond, Expr};

/// An aggregate of a grouped query (or of a whole query), of type `T`:
/// used as a [`Typed`] is (selected, compared in a `having`, ordered by,
/// computed on); [`Aggregate::filter`] keeps some of the rows, Django's
/// `Count("x", filter=Q(…))`. `.expr()` gives it as a `Typed`.
#[derive(Debug)]
pub struct Aggregate<T, N> {
    call: Expr,
    cast: Option<&'static str>,
    filter: Option<Cond>,
    _t: PhantomData<fn() -> (T, N)>,
}

impl<T, N> Clone for Aggregate<T, N> {
    fn clone(&self) -> Self {
        Aggregate {
            call: self.call.clone(),
            cast: self.cast,
            filter: self.filter.clone(),
            _t: PhantomData,
        }
    }
}

impl<T, N> Aggregate<T, N> {
    /// `func(argument)`, cast to `cast` when given (a sum as a `bigint`).
    pub fn new(func: &'static str, argument: Expr, cast: Option<&'static str>) -> Self {
        Self::of_call(Expr::Func(func, vec![argument]), cast)
    }

    /// An aggregate whose call is written: `string_agg(x, sep ORDER BY x)`.
    pub(crate) fn of_call(call: Expr, cast: Option<&'static str>) -> Self {
        Aggregate {
            call,
            cast,
            filter: None,
            _t: PhantomData,
        }
    }

    /// Only the rows where `cond` holds: `FILTER (WHERE cond)`. Several
    /// combine with `AND`, as on a relation. Through a relation to many,
    /// the condition is an `EXISTS`.
    pub fn filter(mut self, cond: Cond) -> Self {
        self.filter = Some(match self.filter.take() {
            Some(first) => first & cond,
            None => cond,
        });
        self
    }

    /// The SQL: `CAST(SUM(x) FILTER (WHERE …) AS bigint)`.
    pub fn into_expr(self) -> Expr {
        let call = match self.filter {
            Some(cond) => Expr::Filtered(Box::new(self.call), Box::new(cond)),
            None => self.call,
        };
        match self.cast {
            Some(sql_type) => Expr::Cast(Box::new(call), sql_type),
            None => call,
        }
    }

    /// The aggregate as an expression, where a `Typed` is asked for.
    pub fn expr(self) -> Typed<T, N> {
        Typed::new(self.into_expr())
    }

    /// The same aggregate, said to be possibly null.
    pub fn nullable(self) -> Typed<T, super::Null> {
        Typed::new(self.into_expr())
    }

    /// The prefix a key's value is sent with: none.
    pub fn prefix(&self) -> Option<&'static str> {
        None
    }
}

/// An aggregate, which a filter applies to: never an expression of the
/// row. What makes `.filter(..)` on a `Typed` a compile error that says
/// so.
#[diagnostic::on_unimplemented(
    message = "a filter (`FILTER (WHERE …)`) is an aggregate's: `{Self}` is not one",
    label = "not `func::count()`, `func::sum(..)`, `func::max(..)`…",
    note = "filter the aggregate (`func::sum(x).filter(cond)`), or the query's rows (`query.filter(cond)`)"
)]
pub trait Aggregated {}

impl<T, N> Typed<T, N> {
    /// Refused when the code compiles: only an [`Aggregate`] has a
    /// filter. Here so that the mistake is told so.
    #[doc(hidden)]
    pub fn filter(self, _cond: Cond) -> Self
    where
        Self: Aggregated,
    {
        self
    }
}

impl<T, N: Nullity> From<Aggregate<T, N>> for Typed<T, N> {
    fn from(aggregate: Aggregate<T, N>) -> Self {
        aggregate.expr()
    }
}

#[cfg(test)]
mod tests;
