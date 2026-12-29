//! [`case`]: a conditional value, Django's `Case(When(…), default=…)`,
//! built branch by branch (`func::case().when(c, v).default(d)`), each
//! branch checked against the case's type as it is added.

use std::marker::PhantomData;

use crate::expr::{Cond, Expr};
use crate::path::{NotNull, Null, Nullity, Operand, Typed};
use crate::sql_type::SqlType;

/// A value that is one value of the row: not through a relation to many,
/// whose rows would each have one.
#[diagnostic::on_unimplemented(
    message = "a branch of a `case` through a relation to many is not one value",
    label = "this value crossed a relation to many",
    note = "aggregate the related rows first (`Train::wagons().sum(|w| w.capacity())`), or test them in the condition (`Train::wagons().any(..)`)"
)]
pub trait OneValue: Nullity {}
impl OneValue for NotNull {}
impl OneValue for Null {}

/// A `CASE` being built: its branches so far, of type `T`; `N` whether
/// one of them may be null. Closed by [`Case::default`] or [`Case::end`].
#[must_use = "a case is closed by `.default(value)` or `.end()`"]
#[derive(Debug)]
pub struct Case<T, N = NotNull> {
    whens: Vec<(Cond, Expr)>,
    _t: PhantomData<fn() -> (T, N)>,
}

/// A conditional value of type `T`: `CASE WHEN … THEN … ELSE … END`,
/// Django's `Case`. `T` is the type of its first branch that is a path or
/// an expression; a case of values says it (`func::case::<String>()`).
///
/// ```ignore
/// # // from: examples/queries/src/computing.rs#case
/// let seats = func::case()
///     .when(Wagon::kind().eq("seats"), Wagon::capacity())
///     .when(Wagon::kind().eq("sleeper"), Wagon::capacity() / 2)
///     .default(0); // Typed<i32>
/// ```
///
/// A value in a branch is cast to `T`'s SQL type (`CAST($4 AS integer)`):
/// PostgreSQL would otherwise read a case of values only as a text. A
/// condition is any [`Cond`]; through a relation to many it is an
/// `EXISTS`, and it never makes a join `INNER` (a case filters no row).
pub fn case<T: SqlType>() -> Case<T, NotNull> {
    Case {
        whens: Vec::new(),
        _t: PhantomData,
    }
}

/// A branch's value as the case writes it: a value cast to `T`.
fn branch<T: SqlType>(value: Expr) -> Expr {
    match value {
        lit @ Expr::Lit(_) => Expr::Cast(Box::new(lit), T::SQL),
        other => other,
    }
}

impl<T: SqlType, N: Nullity> Case<T, N> {
    /// Where `cond` holds, `value` (`WHEN cond THEN value`): a path, an
    /// expression or a value of `T` (a number of any width).
    pub fn when<V>(mut self, cond: Cond, value: V) -> Case<T, N::Join<V::Null>>
    where
        V: Operand<T>,
        V::Null: OneValue,
    {
        self.whens.push((cond, branch::<T>(value.into_expr())));
        Case {
            whens: self.whens,
            _t: PhantomData,
        }
    }

    /// Where no branch holds, `value` (`ELSE value`): the case is closed,
    /// an expression null only where a branch may be.
    pub fn default<V>(self, value: V) -> Typed<T, N::Join<V::Null>>
    where
        V: Operand<T>,
        V::Null: OneValue,
    {
        let value = branch::<T>(value.into_expr());
        Typed::new(match self.whens.is_empty() {
            true => value,
            false => Expr::Case {
                whens: self.whens,
                default: Some(Box::new(value)),
            },
        })
    }

    /// The case closed without a default (`… END`): null where no branch
    /// holds, so read as an `Option`.
    pub fn end(self) -> Typed<T, Null> {
        let null = || Expr::Cast(Box::new(Expr::Lit(crate::Value::Null)), T::SQL);
        Typed::new(match self.whens.is_empty() {
            true => null(),
            false => Expr::Case {
                whens: self.whens,
                default: None,
            },
        })
    }
}

#[cfg(test)]
mod tests;
