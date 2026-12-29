//! The functions of numbers: `abs`, `round`, `ceil`, `floor` (Django's
//! `Abs`, `Round`, `Ceil`, `Floor`), and `round_to` on a decimal.

use super::{Path, Typed};
use crate::expr::Expr;
use crate::sql_type::SqlType;

mod sealed {
    /// The number types only.
    pub trait Sealed {}
    impl Sealed for i16 {}
    impl Sealed for i32 {}
    impl Sealed for i64 {}
    impl Sealed for f32 {}
    impl Sealed for f64 {}
    #[cfg(feature = "decimal")]
    impl Sealed for rust_decimal::Decimal {}
}

/// A number: an integer of any width, a float, a decimal.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a number",
    label = "not an integer, a float or a decimal",
    note = "a text holding a number is `.cast::<f64>()` first"
)]
pub trait Number: sealed::Sealed + SqlType {}
impl<T: sealed::Sealed + SqlType> Number for T {}

/// `CAST(name(value) AS <T>)`: PostgreSQL rounds an integer as a
/// `numeric` and a `real` as a `double precision`; the cast gives the
/// column's type back.
fn rounded<T: Number, N>(name: &'static str, value: Expr) -> Typed<T, N> {
    Typed::new(Expr::Cast(Box::new(Expr::Func(name, vec![value])), T::SQL))
}

macro_rules! numbers {
    ($ty:ident) => {
        impl<T, N> $ty<T, N> {
            /// The value without its sign (`ABS`), Django's `Abs`.
            pub fn abs(self) -> Typed<T, N>
            where
                T: Number,
            {
                Typed::new(Expr::Func("ABS", vec![self.into_expr()]))
            }

            /// The nearest whole number, of the value's type (`ROUND`),
            /// Django's `Round`; half away from zero on a decimal, to
            /// the even one on a float, as PostgreSQL does.
            pub fn round(self) -> Typed<T, N>
            where
                T: Number,
            {
                rounded("ROUND", self.into_expr())
            }

            /// The whole number above (`CEIL`), Django's `Ceil`.
            pub fn ceil(self) -> Typed<T, N>
            where
                T: Number,
            {
                rounded("CEIL", self.into_expr())
            }

            /// The whole number below (`FLOOR`), Django's `Floor`.
            pub fn floor(self) -> Typed<T, N>
            where
                T: Number,
            {
                rounded("FLOOR", self.into_expr())
            }
        }

        #[cfg(feature = "decimal")]
        impl<N> $ty<rust_decimal::Decimal, N> {
            /// The decimal rounded to `digits` after the point
            /// (`ROUND(x, 2)`), Django's `Round(x, precision=2)`. Decimals
            /// only: PostgreSQL rounds no float to a number of digits.
            pub fn round_to(self, digits: i32) -> Typed<rust_decimal::Decimal, N> {
                let digits = Expr::Lit(crate::Value::Int(digits.into()));
                Typed::new(Expr::Func("ROUND", vec![self.into_expr(), digits]))
            }
        }
    };
}

numbers!(Path);

numbers!(Typed);

#[cfg(test)]
mod tests;
