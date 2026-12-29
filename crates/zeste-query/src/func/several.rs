//! The functions of several values of one type, given as a tuple
//! ([`Operands`]): `coalesce`, `greatest`, `least`, `concat`,
//! `call_with` (any function of the database); and `null_if`, of two.

use crate::expr::Expr;
use crate::path::{NotNull, Null, Nullity, Operand, Typed};
use crate::value::Value;

/// Two to eight values of type `T`, a tuple: each a path, an expression
/// or a value (`(Stop::arrives_at(), func::now())`). It gives their
/// expressions, and whether all of them may be null ([`Nullity::Meet`]).
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a tuple of two to eight values of type `{T}`",
    label = "each element a path, an expression or a value of one type",
    note = "several values are a tuple: `func::coalesce((a, b))`; a value of another type is `.cast::<U>()` first"
)]
pub trait Operands<T> {
    /// Null only when all of them are.
    type Null: Nullity;
    /// Each value's expression, and whether it may be null.
    fn into_exprs(self) -> Vec<(Expr, bool)>;
}

/// `<<A as Nullity>::Meet<B> as Nullity>::Meet<C>`…: null when all are.
macro_rules! meet {
    ($first:ident $(, $rest:ident)*) => {
        meet!(@acc $first::Null; $($rest),*)
    };
    (@acc $acc:ty;) => { $acc };
    (@acc $acc:ty; $next:ident $(, $rest:ident)*) => {
        meet!(@acc <$acc as Nullity>::Meet<$next::Null>; $($rest),*)
    };
}

macro_rules! operands {
    ($($name:ident),+) => {
        impl<T, $($name: Operand<T>),+> Operands<T> for ($($name,)+) {
            type Null = meet!($($name),+);
            #[allow(non_snake_case)]
            fn into_exprs(self) -> Vec<(Expr, bool)> {
                let ($($name,)+) = self;
                vec![$(($name.into_expr(), <$name::Null as Nullity>::NULLABLE)),+]
            }
        }
    };
}

operands!(A, B);
operands!(A, B, C);
operands!(A, B, C, D);
operands!(A, B, C, D, E);
operands!(A, B, C, D, E, F);
operands!(A, B, C, D, E, F, G);
operands!(A, B, C, D, E, F, G, H);

fn call<T, N>(name: &'static str, operands: impl Operands<T>) -> Typed<T, N> {
    let args = operands.into_exprs().into_iter().map(|(e, _)| e).collect();
    Typed::new(Expr::Func(name, args))
}

/// `COALESCE(a, b, …)`: the first that is not null, Django's `Coalesce`.
/// Null only when all of them may be: `func::coalesce((Stop::arrives_at(),
/// func::now()))` is not.
pub fn coalesce<T, O: Operands<T>>(operands: O) -> Typed<T, O::Null> {
    call("COALESCE", operands)
}

/// `GREATEST(a, b, …)`, the largest, nulls left aside (PostgreSQL's):
/// Django's `Greatest`. Null only when all are.
pub fn greatest<T, O: Operands<T>>(operands: O) -> Typed<T, O::Null> {
    call("GREATEST", operands)
}

/// `LEAST(a, b, …)`, the smallest, nulls left aside: Django's `Least`.
pub fn least<T, O: Operands<T>>(operands: O) -> Typed<T, O::Null> {
    call("LEAST", operands)
}

/// A call to a function the database defines, of two to eight
/// arguments of one type `A`, giving a `T`: `func::call_with::<String,
/// String>("ltrim", (Article::ucode(), "0"))` is `ltrim("ucode", $1)`. The
/// name is part of the program, never user input.
///
/// As [`call`](super::call): the result is said not to be null, as the
/// developer's choice of `T` is theirs; `.nullable()` says otherwise.
/// Arguments of several types, or a function of the application's
/// called often: [`sql_function!`](super::SqlFunction) declares it once,
/// typed.
pub fn call_with<T, A>(name: &'static str, arguments: impl Operands<A>) -> Typed<T> {
    let args = arguments.into_exprs().into_iter().map(|(e, _)| e).collect();
    Typed::new(Expr::Func(name, args))
}

/// `NULLIF(value, other)`: null where `value` is `other`, Django's
/// `NullIf` (`func::null_if(Station::city(), "")`).
pub fn null_if<T>(value: impl Operand<T>, other: impl Operand<T>) -> Typed<T, Null> {
    Typed::new(Expr::Func(
        "NULLIF",
        vec![value.into_expr(), other.into_expr()],
    ))
}

/// The texts end to end, never null: Django's `Concat` as it writes it on
/// PostgreSQL, `COALESCE(a, '') || CAST($1 AS text) || …`, a null read as an empty
/// text (and the expression immutable: usable in an index). Texts only:
/// another value is `.cast::<String>()` first, so the conversion is seen.
pub fn concat<O: Operands<String>>(operands: O) -> Typed<String, NotNull> {
    let mut parts = operands.into_exprs().into_iter().map(|(e, nullable)| {
        match (e, nullable) {
            (Expr::Lit(Value::Null), _) => Expr::Quoted(""),
            // Typed, so that two values side by side are texts.
            (lit @ Expr::Lit(_), _) => Expr::Cast(Box::new(lit), "text"),
            (e, true) => Expr::Func("COALESCE", vec![e, Expr::Quoted("")]),
            (e, false) => e,
        }
    });
    let first = parts.next().unwrap_or(Expr::Quoted(""));
    let joined = parts.fold(first, |left, right| {
        Expr::Infix(Box::new(left), "||", Box::new(right))
    });
    Typed::new(joined)
}

#[cfg(test)]
mod tests;
