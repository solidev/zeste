//! The operators of a path: comparisons (`eq`, `lt`, `in_`…), arithmetic
//! and negation, each written once by a macro for [`Path`] and [`Typed`]
//! (the texts' are in `text.rs`).

use super::{Aggregate, Compared, Nullity, Operand, OrderItem, Path, Single, Typed};
use crate::expr::{Cond, Expr, Op};
use crate::query::Select;
use crate::value::Value;

/// A comparison; with `None` (NULL), `eq` is `IS NULL` and `ne` `IS NOT
/// NULL`, as Django's `filter(x=None)` and `exclude(x=None)`.
fn compare(lhs: Expr, op: Op, rhs: Expr) -> Cond {
    match (op, &rhs) {
        (Op::Eq, Expr::Lit(Value::Null)) => Cond::IsNull(lhs, true),
        (Op::Ne, Expr::Lit(Value::Null)) => Cond::IsNull(lhs, false),
        _ => Cond::Cmp(lhs, op, rhs),
    }
}

macro_rules! comparisons {
    ($($name:ident => $op:ident),* $(,)?) => {$(
        #[doc = concat!("The condition `self ", stringify!($op), " rhs`: `rhs` a value, a column or an expression of `T`'s kind.")]
        pub fn $name(self, rhs: impl Compared<T>) -> Cond {
            compare(self.into_expr(), Op::$op, rhs.into_compared())
        }
    )*};
}

/// Operators shared by `Path<T>` and `Typed<T>`.
macro_rules! typed_ops {
    ($ty:ident) => {
        impl<T, N> $ty<T, N> {
            comparisons!(
                eq => Eq, ne => Ne, lt => Lt, le => Le, gt => Gt, ge => Ge,
                distinct_from => DistinctFrom, not_distinct_from => NotDistinctFrom,
            );

            /// `IN (…)`. An empty list matches nothing.
            pub fn in_<V: Operand<T>>(self, values: impl IntoIterator<Item = V>) -> Cond {
                let values: Vec<Expr> = values.into_iter().map(Operand::into_expr).collect();
                if values.is_empty() {
                    return Cond::Const(false);
                }
                Cond::In(self.into_expr(), values)
            }

            /// `IN (SELECT …)`: the subquery must select one column.
            pub fn in_sub(self, sub: impl Into<Select>) -> Cond {
                Cond::InSub(self.into_expr(), Box::new(sub.into()))
            }

            /// `IS NULL`.
            pub fn is_null(self) -> Cond
            where
                N: Single,
            {
                Cond::IsNull(self.into_expr(), true)
            }

            /// `IS NOT NULL`.
            pub fn is_not_null(self) -> Cond
            where
                N: Single,
            {
                Cond::IsNull(self.into_expr(), false)
            }

            /// Ascending, in an `order_by`.
            pub fn asc(self) -> OrderItem
            where
                N: Nullity,
            {
                OrderItem::new(self.into_expr(), false, N::NULLABLE)
            }

            /// Descending, in an `order_by`.
            pub fn desc(self) -> OrderItem
            where
                N: Nullity,
            {
                OrderItem::new(self.into_expr(), true, N::NULLABLE)
            }
        }
    };
}

typed_ops!(Path);

typed_ops!(Typed);

typed_ops!(Aggregate);

/// Arithmetic on numbers: `Path<i64> + 1`, `price * quantity`, what
/// Django's `F()` expressions are for (`F("count") + 1`). The right side is
/// a value, a column or an expression of the same type; the result is an
/// expression, to compare, to order by, or to write
/// (`Update::set(UserFile::count(), UserFile::count() + 1)`): computed by the
/// database, so that two writes at once are both counted.
macro_rules! arithmetic {
    ($($num:ty),* $(,)?) => {$(
        arithmetic!(@ops Path<$num, N>, $num);
        arithmetic!(@ops Typed<$num, N>, $num);
        arithmetic!(@ops Aggregate<$num, N>, $num);
    )*};
    (@ops $left:ty, $num:ty) => {
        arithmetic!(@op $left, $num, Add, add, "+");
        arithmetic!(@op $left, $num, Sub, sub, "-");
        arithmetic!(@op $left, $num, Mul, mul, "*");
        arithmetic!(@op $left, $num, Div, div, "/");
    };
    (@op $left:ty, $num:ty, $trait:ident, $method:ident, $sql:literal) => {
        impl<N: Nullity, R: Operand<$num>> std::ops::$trait<R> for $left {
            type Output = Typed<$num, N::Join<R::Null>>;
            fn $method(self, right: R) -> Self::Output {
                Typed::new(Expr::Infix(Box::new(self.into_expr()), $sql, Box::new(right.into_expr())))
            }
        }
    };
}

arithmetic!(i16, i32, i64, f32, f64);

macro_rules! negation {
    ($($num:ty),*) => {$(
        impl<N> std::ops::Neg for Path<$num, N> {
            type Output = Typed<$num, N>;
            fn neg(self) -> Self::Output {
                Typed::new(Expr::Func("-", vec![self.into_expr()]))
            }
        }

        impl<N> std::ops::Neg for Typed<$num, N> {
            type Output = Typed<$num, N>;
            fn neg(self) -> Self::Output {
                Typed::new(Expr::Func("-", vec![self.into_expr()]))
            }
        }
    )*};
}

negation!(i16, i32, i64, f32, f64);
