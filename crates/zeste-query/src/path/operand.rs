//! What a path is compared with: an [`Operand`] of its type (another path,
//! an expression, a literal) and, for numbers, [`Compared`], so that an
//! `i32` column takes an `i64` literal and a typed key only its own key.

use super::{Aggregate, NotNull, Null, Nullity, Path, Typed};
use crate::expr::Expr;
use crate::value::Value;

/// What can be compared to a column of type `T`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a value of type `{T}`",
    label = "not a path, an expression or a value of type `{T}`",
    note = "a value of another type is converted by the database with `.cast::<{T}>()`"
)]
pub trait Operand<T> {
    /// Whether the value it gives may be null.
    type Null: Nullity;
    /// The operand as an expression: a parameter for a value.
    fn into_expr(self) -> Expr;
}

impl<T, N: Nullity> Operand<T> for Path<T, N> {
    type Null = N;
    fn into_expr(self) -> Expr {
        Expr::Col(self.r)
    }
}

impl<T, N: Nullity> Operand<T> for Typed<T, N> {
    type Null = N;
    fn into_expr(self) -> Expr {
        self.e
    }
}

impl<T, N: Nullity> Operand<T> for Aggregate<T, N> {
    type Null = N;
    fn into_expr(self) -> Expr {
        Aggregate::into_expr(self)
    }
}

macro_rules! literal_operand {
    ($($rust:ty => $sql:ty),* $(,)?) => {$(
        impl Operand<$sql> for $rust {
            type Null = NotNull;
            fn into_expr(self) -> Expr {
                Expr::Lit(Value::from(self))
            }
        }
    )*};
}

literal_operand!(bool => bool, String => String, &str => String);

literal_operand!(
    jiff::civil::Date => jiff::civil::Date,
    jiff::civil::Time => jiff::civil::Time,
    jiff::Timestamp => jiff::Timestamp,
);

/// Every type written as a value is an operand of its own paths.
impl<T: crate::value::ToValue> Operand<T> for T {
    type Null = NotNull;
    fn into_expr(self) -> Expr {
        Expr::Lit(self.to_value())
    }
}

/// A number is an operand of a column of any width of its kind: a path
/// has the width of its column (`Path<i32>` for an `integer`), and
/// `platforms().eq(10)` and `.eq(n)` with an `i64` are written the same.
/// The database compares them as it does.
///
/// Numbers only: a column or an expression is an operand of its own
/// width alone. Were a `Path<i64>` an operand of an `i32` too, `sum(path)`
/// and every function that takes "an operand of some type" could no
/// longer tell which type is meant.
macro_rules! number_operands {
    ($variant:ident, $wide:ty: $($width:tt),*) => {
        number_operands!(@each $variant, $wide, [$($width),*], [$($width),*]);
    };
    (@each $variant:ident, $wide:ty, [$($value:tt),*], $columns:tt) => {$(
        number_operands!(@value $variant, $wide, $value, $columns);
    )*};
    (@value $variant:ident, $wide:ty, $value:tt, [$($column:tt),*]) => {$(
        impl Operand<$column> for $value {
            type Null = NotNull;
            fn into_expr(self) -> Expr {
                Expr::Lit(Value::$variant(<$wide>::from(self)))
            }
        }
    )*};
}

number_operands!(Int, i64: i16, i32, i64);

number_operands!(Float, f64: f32, f64);

impl Operand<Vec<String>> for Vec<String> {
    type Null = NotNull;
    fn into_expr(self) -> Expr {
        Expr::Lit(Value::TextArray(self))
    }
}

impl Operand<Vec<i64>> for Vec<i64> {
    type Null = NotNull;
    fn into_expr(self) -> Expr {
        Expr::Lit(Value::IntArray(self))
    }
}

impl Operand<Vec<i32>> for Vec<i32> {
    type Null = NotNull;
    fn into_expr(self) -> Expr {
        Expr::Lit(Value::IntArray(self.into_iter().map(i64::from).collect()))
    }
}

/// `None` is NULL: what a nullable column is set to.
impl<T, V: Operand<T>> Operand<T> for Option<V> {
    type Null = Null;
    fn into_expr(self) -> Expr {
        match self {
            Some(value) => value.into_expr(),
            None => Expr::Lit(Value::Null),
        }
    }
}

/// What a column of type `T` can be compared with: an operand of its
/// type, and, for a number, a column or an expression of another width
/// (`Stop::position().eq(Wagon::id())`, an `integer` and a `bigint`).
///
/// Comparisons take this; what gives a value of a type (`sum`, `coalesce`,
/// a column set by an update) takes an [`Operand`], which is of one type.
#[diagnostic::on_unimplemented(
    message = "a `{T}` column cannot be compared with `{Self}`",
    label = "not a `{T}`, nor a value or a column it compares with"
)]
pub trait Compared<T> {
    /// The value as an expression of `T`'s side of the comparison.
    fn into_compared(self) -> Expr;
}

impl<T, V: Operand<T>> Compared<T> for V {
    fn into_compared(self) -> Expr {
        self.into_expr()
    }
}

macro_rules! compared_widths {
    ($($column:ty: $($other:ty),*;)*) => {$($(
        impl<N> Compared<$column> for Path<$other, N> {
            fn into_compared(self) -> Expr {
                self.into_expr()
            }
        }
        impl<N> Compared<$column> for Typed<$other, N> {
            fn into_compared(self) -> Expr {
                self.into_expr()
            }
        }
    )*)*};
}

compared_widths!(
    i16: i32, i64;
    i32: i16, i64;
    i64: i16, i32;
    f32: f64;
    f64: f32;
);

/// A typed key's column or expression compared with a raw key's (a key
/// declared by its table's name): the raw column may hold its model's
/// keys. The other way is `zeste-db`'s (`Id`).
macro_rules! typed_key_compared {
    ($($raw:ty),*) => {$(
        impl<K: crate::TypedKey<Raw = $raw>, N: Nullity> Compared<$raw> for Path<K, N> {
            fn into_compared(self) -> Expr {
                self.into_expr()
            }
        }
        impl<K: crate::TypedKey<Raw = $raw>, N: Nullity> Compared<$raw> for Typed<K, N> {
            fn into_compared(self) -> Expr {
                self.into_expr()
            }
        }
    )*};
}

typed_key_compared!(i64, String, uuid::Uuid);
