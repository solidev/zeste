//! Arithmetic of dates, times and intervals, each operation typed:
//!
//! | Expression | SQL | Type |
//! | --- | --- | --- |
//! | moment `-` moment | `x - y` | `Interval` |
//! | moment `±` interval | `x + y` | the moment's |
//! | time `-` time, time `±` interval | | `Interval`, `Time` |
//! | interval `±` interval, `*` `/` a float, `-` | | `Interval` |
//! | date `±` `i32` days, date `-` date | | `Date`, `i32` |
//!
//! The right side is a path, an expression or a value of the concrete
//! type each operation takes (`impl`s per type, not on `impl Operand`,
//! which would overlap: a moment minus a moment and minus an interval). A
//! value is cast to its type (`CAST($1 AS interval)`): PostgreSQL could
//! not tell which `-` a parameter is for.

use jiff::{
    Timestamp,
    civil::{Date, DateTime, Time},
};

use super::{NotNull, Nullity, Path, Typed};
use crate::expr::Expr;
use crate::interval::Interval;
use crate::sql_type::SqlType;

/// `(left op right)`, a value on the right cast to its type.
fn infix<R: SqlType, U, N>(left: Expr, op: &'static str, right: Expr) -> Typed<U, N> {
    let right = match right {
        lit @ Expr::Lit(_) => Expr::Cast(Box::new(lit), R::SQL),
        other => other,
    };
    Typed::new(Expr::Infix(Box::new(left), op, Box::new(right)))
}

/// `$left $op $right = $out` for each left form (a path, an expression),
/// and each right form (a path, an expression, a value).
macro_rules! operation {
    ($trait:ident, $method:ident, $sql:literal: $left:ty, $right:ty => $out:ty) => {
        operation!(@left Path, $trait, $method, $sql, $left, $right, $out);
        operation!(@left Typed, $trait, $method, $sql, $left, $right, $out);
    };
    (@left $form:ident, $trait:ident, $method:ident, $sql:literal, $left:ty, $right:ty, $out:ty) => {
        impl<N: Nullity, M: Nullity> std::ops::$trait<Path<$right, M>> for $form<$left, N> {
            type Output = Typed<$out, N::Join<M>>;
            fn $method(self, right: Path<$right, M>) -> Self::Output {
                infix::<$right, _, _>(self.into_expr(), $sql, right.into_expr())
            }
        }
        impl<N: Nullity, M: Nullity> std::ops::$trait<Typed<$right, M>> for $form<$left, N> {
            type Output = Typed<$out, N::Join<M>>;
            fn $method(self, right: Typed<$right, M>) -> Self::Output {
                infix::<$right, _, _>(self.into_expr(), $sql, right.into_expr())
            }
        }
        impl<N: Nullity> std::ops::$trait<$right> for $form<$left, N> {
            type Output = Typed<$out, N::Join<NotNull>>;
            fn $method(self, right: $right) -> Self::Output {
                let right = Expr::Lit(crate::value::Value::from(right));
                infix::<$right, _, _>(self.into_expr(), $sql, right)
            }
        }
    };
}

operation!(Sub, sub, "-": Timestamp, Timestamp => Interval);
operation!(Add, add, "+": Timestamp, Interval => Timestamp);
operation!(Sub, sub, "-": Timestamp, Interval => Timestamp);
operation!(Sub, sub, "-": DateTime, DateTime => Interval);
operation!(Add, add, "+": DateTime, Interval => DateTime);
operation!(Sub, sub, "-": DateTime, Interval => DateTime);
operation!(Sub, sub, "-": Time, Time => Interval);
operation!(Add, add, "+": Time, Interval => Time);
operation!(Sub, sub, "-": Time, Interval => Time);
operation!(Add, add, "+": Interval, Interval => Interval);
operation!(Sub, sub, "-": Interval, Interval => Interval);
operation!(Mul, mul, "*": Interval, f64 => Interval);
operation!(Div, div, "/": Interval, f64 => Interval);
operation!(Add, add, "+": Date, i32 => Date);
operation!(Sub, sub, "-": Date, i32 => Date);
operation!(Sub, sub, "-": Date, Date => i32);

macro_rules! negation {
    ($($form:ident),*) => {$(
        impl<N> std::ops::Neg for $form<Interval, N> {
            type Output = Typed<Interval, N>;
            fn neg(self) -> Self::Output {
                Typed::new(Expr::Func("-", vec![self.into_expr()]))
            }
        }
    )*};
}

negation!(Path, Typed);

macro_rules! epoch {
    ($($form:ident),*) => {$(
        impl<N> $form<Interval, N> {
            /// The interval in seconds, with their fraction (`EXTRACT(EPOCH
            /// FROM x)`): for what the database does not compute on
            /// intervals (a ratio, a mean in hours).
            pub fn epoch(self) -> Typed<f64, N> {
                let extracted = Expr::Wrapped("EXTRACT(EPOCH FROM {})", Box::new(self.into_expr()));
                Typed::new(Expr::Cast(Box::new(extracted), "double precision"))
            }
        }
    )*};
}

epoch!(Path, Typed);

#[cfg(test)]
mod tests;
