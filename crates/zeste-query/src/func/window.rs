//! Window functions (Django's `Window`, `RowNumber`, `Rank`, `Lag`…): a
//! value of each row computed over the rows of its partition, in an
//! order, without grouping them. A [`Window`] says the partition and the
//! order; a [`WindowFn`] (`row_number`, `rank`, `lag`…) or an aggregate
//! (`func::sum(x)`) is computed `over` it, a [`Typed`] the query selects
//! or orders by.
//!
//! ```ignore
//! # // from: examples/queries/src/computing.rs#window
//! let by_city = Window::new()
//!     .partition_by(Station::city())
//!     .order_by([Station::platforms().desc()]);
//! let query = Query::<Station>::new().select((
//!     Station::name(),
//!     func::rank().over(&by_city), // 1 for the biggest of each city
//!     func::sum(Station::platforms()).over(&by_city), // a running total
//! ));
//! ```
//!
//! A window function is computed after the query's `WHERE`: a condition
//! on its value is written on a CTE or a sub-query that selects it
//! (PostgreSQL refuses it in the `WHERE` of its own query).

use std::marker::PhantomData;

use crate::expr::Expr;
use crate::path::{Aggregate, NotNull, Null, Nullity, Operand, OrderItem, SelectList, Typed};

/// The rows a window function sees for each row: its partition (the rows
/// of the same keys, every row without one) and their order.
#[derive(Debug, Clone, Default)]
pub struct Window {
    pub(crate) partition: Vec<Expr>,
    pub(crate) order: Vec<OrderItem>,
}

impl Window {
    /// Every row of the query, in no order.
    pub fn new() -> Window {
        Window::default()
    }

    /// The rows of the same `keys` (`PARTITION BY`): one key, or a tuple.
    pub fn partition_by(mut self, keys: impl SelectList) -> Window {
        let keys = keys.into_items().into_iter().map(|item| item.expr);
        self.partition.extend(keys);
        self
    }

    /// Their order (`ORDER BY`): what `rank` ranks by, what `lag` looks
    /// back along, what makes an aggregate a running one.
    pub fn order_by(mut self, order: impl IntoIterator<Item = OrderItem>) -> Window {
        self.order.extend(order);
        self
    }
}

/// A function computed over a window, of type `T`: [`WindowFn::over`].
#[derive(Debug)]
pub struct WindowFn<T, N> {
    call: Expr,
    _t: PhantomData<fn() -> (T, N)>,
}

impl<T, N: Nullity> WindowFn<T, N> {
    fn new(call: Expr) -> WindowFn<T, N> {
        WindowFn {
            call,
            _t: PhantomData,
        }
    }

    /// Its value for each row, over `window`.
    pub fn over(self, window: &Window) -> Typed<T, N> {
        over(self.call, window)
    }
}

impl<T, N: Nullity> Aggregate<T, N> {
    /// The aggregate over a window rather than a group: each row keeps
    /// its own, with the sum (the count, the average) of its partition,
    /// or a running one when the window is ordered.
    pub fn over(self, window: &Window) -> Typed<T, N> {
        over(self.into_expr(), window)
    }
}

/// `call OVER (…)`; an aggregate cast (a sum as a `bigint`) is cast
/// around its window: `CAST(SUM(x) OVER (…) AS bigint)`.
fn over<T, N>(call: Expr, window: &Window) -> Typed<T, N> {
    let windowed = |call: Expr| Expr::Over {
        call: Box::new(call),
        partition: window.partition.clone(),
        order: window.order.clone(),
    };
    Typed::new(match call {
        Expr::Cast(inner, sql_type) => Expr::Cast(Box::new(windowed(*inner)), sql_type),
        call => windowed(call),
    })
}

/// The row's number in its partition, from 1, in the window's order
/// (Django's `RowNumber`).
pub fn row_number() -> WindowFn<i64, NotNull> {
    WindowFn::new(Expr::Raw("row_number()"))
}

/// The row's rank in its partition, ties sharing one and leaving gaps
/// (1, 1, 3): Django's `Rank`.
pub fn rank() -> WindowFn<i64, NotNull> {
    WindowFn::new(Expr::Raw("rank()"))
}

/// The same without gaps (1, 1, 2): Django's `DenseRank`.
pub fn dense_rank() -> WindowFn<i64, NotNull> {
    WindowFn::new(Expr::Raw("dense_rank()"))
}

/// The row's relative rank, from 0 to 1: Django's `PercentRank`.
pub fn percent_rank() -> WindowFn<f64, NotNull> {
    WindowFn::new(Expr::Raw("percent_rank()"))
}

/// The share of the partition's rows up to this one, ties included:
/// Django's `CumeDist`.
pub fn cume_dist() -> WindowFn<f64, NotNull> {
    WindowFn::new(Expr::Raw("cume_dist()"))
}

/// Which of `buckets` groups of equal size the row falls in, from 1:
/// Django's `Ntile`.
pub fn ntile(buckets: u32) -> WindowFn<i64, NotNull> {
    let call = format!("CAST(ntile({buckets}) AS bigint)");
    WindowFn::new(Expr::Raw(Box::leak(call.into_boxed_str())))
}

/// `value` on the row `offset` before this one in the window's order:
/// null on the first ones (Django's `Lag`).
pub fn lag<T>(value: impl Operand<T>, offset: u32) -> WindowFn<T, Null> {
    WindowFn::new(Expr::Func(
        "lag",
        vec![value.into_expr(), Expr::Raw(leaked(offset))],
    ))
}

/// `value` on the row `offset` after this one: null on the last ones
/// (Django's `Lead`).
pub fn lead<T>(value: impl Operand<T>, offset: u32) -> WindowFn<T, Null> {
    WindowFn::new(Expr::Func(
        "lead",
        vec![value.into_expr(), Expr::Raw(leaked(offset))],
    ))
}

/// `value` on the partition's first row in the window's order (Django's
/// `FirstValue`).
pub fn first_value<T, V: Operand<T>>(value: V) -> WindowFn<T, V::Null> {
    WindowFn::new(Expr::Func("first_value", vec![value.into_expr()]))
}

/// A number written in the SQL (an offset): the program's, not a value
/// sent.
fn leaked(n: u32) -> &'static str {
    Box::leak(n.to_string().into_boxed_str())
}
