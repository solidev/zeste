//! SQL functions as typed expressions: the values of the query
//! (`value`, `int`, `text`, `now`), the aggregates (`count`, `sum`…,
//! `string_agg`),
//! `call`; and, by concern, `several.rs` (`coalesce`, `greatest`, `least`,
//! `concat`, `null_if`, `call_with`: a tuple of values), `case.rs`
//! (`case`, a conditional value), `declared.rs` (what
//! `zeste::sql_function!` writes on: [`SqlFunction`]); `window.rs` (window
//! functions over a [`Window`]).

mod case;
mod declared;
mod several;
mod window;

pub use case::{Case, OneValue, case};
#[doc(hidden)]
pub use declared::__declared;
pub use declared::{NotNullArgument, SqlFunction};
pub use several::{Operands, call_with, coalesce, concat, greatest, least, null_if};
pub use window::{
    Window, WindowFn, cume_dist, dense_rank, first_value, lag, lead, ntile, percent_rank, rank,
    row_number,
};

use jiff::Timestamp;

use crate::expr::Expr;
use crate::path::{Aggregate, Averaged, NotNull, Null, Operand, Summable, Typed};
use crate::sql_type::SqlType;
use crate::value::Value;

/// A value of the query, typed `T`: `CAST($1 AS <T's SQL type>)`, what a
/// branch of a union is marked with, a constant to select, compare or
/// order by (Django's `Value`). A bare parameter has no type of its own
/// where nothing gives it one (a `SELECT` list): the cast says it.
///
/// `func::value::<i32>(5)`, `func::value::<Date>(day)`; `None` is a
/// null of that type.
pub fn value<T: SqlType, V: Operand<T>>(value: V) -> Typed<T, V::Null> {
    Typed::new(Expr::Cast(Box::new(value.into_expr()), T::SQL))
}

/// A whole number as a value of the query: `func::value::<i64>(n)`.
pub fn int(value: i64) -> Typed<i64> {
    self::value::<i64, i64>(value)
}

/// A text as a value of the query: `func::value::<String>(text)`.
pub fn text(value: impl Into<String>) -> Typed<String> {
    self::value::<String, String>(value.into())
}

/// The time the current transaction began (`NOW()`), Django's `Now`: a
/// moment. A `DateTime` column compares with the time of a zone,
/// `func::now().in_zone(tz)`.
pub fn now() -> Typed<Timestamp> {
    Typed::new(Expr::Raw("NOW()"))
}

/// The aggregates of a grouped query (`Query::group_by`), or of a whole
/// query without groups, each an [`Aggregate`]: an expression that also
/// takes a filter (`func::count().filter(cond)`). For an aggregate over a
/// relation of each row, see [`Related`](crate::Related).
///
/// `COUNT(*)`: how many rows in the group.
pub fn count() -> Aggregate<i64, NotNull> {
    Aggregate::new("COUNT", Expr::Raw("*"), None)
}

/// The average of a value over the group, null when it has none.
pub fn avg<T: Averaged>(value: impl Operand<T>) -> Aggregate<T::Avg, Null> {
    Aggregate::new("AVG", value.into_expr(), Some(T::CAST))
}

/// The sum of a value over the group, null when it has none.
pub fn sum<T: Summable>(value: impl Operand<T>) -> Aggregate<T::Sum, Null> {
    Aggregate::new("SUM", value.into_expr(), Some(T::CAST))
}

/// The smallest value of the group.
pub fn min<T>(value: impl Operand<T>) -> Aggregate<T, Null> {
    Aggregate::new("MIN", value.into_expr(), None)
}

/// The largest value of the group.
pub fn max<T>(value: impl Operand<T>) -> Aggregate<T, Null> {
    Aggregate::new("MAX", value.into_expr(), None)
}

/// The standard deviation of a value over the group as a whole population
/// (Django's `StdDev`).
pub fn std_dev<T>(value: impl Operand<T>) -> Aggregate<f64, Null> {
    Aggregate::new("STDDEV_POP", value.into_expr(), Some("double precision"))
}

/// The texts of the group joined by `separator`, sorted:
/// `string_agg(x, sep ORDER BY x)`, Django's `StringAgg` (always in the
/// value's order, so that an answer is the same each time). Null without
/// rows, as in SQL.
pub fn string_agg(
    value: impl Operand<String>,
    separator: impl Into<String>,
) -> Aggregate<String, Null> {
    let separator = Expr::Lit(Value::Text(separator.into()));
    let call = Expr::OrderedAgg("string_agg", Box::new(value.into_expr()), vec![separator]);
    Aggregate::of_call(call, None)
}

/// A call to a function the database defines, giving a `T`. The name is part
/// of the program, never user input.
///
/// What a function gives is not known: the result is said not to be null,
/// as the developer's choice of `T` is theirs. One that may give a null
/// says so with `.nullable()`, and is then read as an `Option<T>`.
pub fn call<T, A>(name: &'static str, argument: impl Operand<A>) -> Typed<T> {
    Typed::new(Expr::Func(name, vec![argument.into_expr()]))
}
