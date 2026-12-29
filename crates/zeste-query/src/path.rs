//! Typed paths. `Path<T>` designates a column of type `T` reached through
//! hops; its methods produce [`Cond`](crate::Cond)s, checking operand types at compile
//! time.
//!
//! [`Path`] and [`Typed`] are here, with what a path knows of its value's
//! absence ([`Nullity`]); the rest by concern: `prefix.rs` ([`Prefix`], the
//! hops so far), `related.rs` ([`Related`], a relation to many),
//! `operand.rs` (what a path is compared with), `ops.rs` (comparisons,
//! arithmetic), `text.rs` (text matching and functions), `numbers.rs`
//! (`abs`, `round`…), `arrays.rs` (the operators of those
//! columns; a JSON column's are in [`json`](crate::json)), `select.rs` (what a query selects and orders by), `read.rs`
//! (how a selected row is read), `cast.rs` (`.cast::<U>()`), `dates.rs`
//! (the parts of dates and their truncations), `aggregate.rs` (what
//! `func::count()` gives, and its filter), `moments.rs` (the arithmetic of
//! dates, times and intervals).

mod aggregate;
mod arrays;
mod cast;
mod dates;
mod moments;
mod numbers;
mod operand;
mod ops;
mod prefix;
mod read;
mod related;
mod select;
mod text;

pub use aggregate::Aggregate;
pub use arrays::ChoiceOf;
pub use dates::{DatePart, Moment, Temporal, TimePart, Unit, Zoned};
pub use numbers::Number;
pub use operand::{Compared, Operand};
pub use prefix::Prefix;
pub use read::{ReadAs, ReadsRow};
pub use related::Related;
pub use select::{Aliased, Column, OrderItem, SelectItem, SelectList, Untyped};
pub use text::{TrigramFeature, like_escape};

use std::marker::PhantomData;

use crate::expr::{Expr, PathRef};

// --- What a path knows of its value's absence ------------------------------

/// The value is there: a column that is not null, reached along keys that
/// are not null.
#[derive(Debug, Clone, Copy)]
pub struct NotNull;
/// The value may be missing: a nullable column, a nullable key crossed on
/// the way, an aggregate over no row.
#[derive(Debug, Clone, Copy)]
pub struct Null;
/// The path crossed a relation to many: in a filter it means "some row"
/// (`EXISTS`), selected it may be missing and multiplies the rows.
#[derive(Debug, Clone, Copy)]
pub struct Many;

mod sealed {
    /// Implemented by [`NotNull`](super::NotNull), [`Null`](super::Null) and
    /// [`Many`](super::Many) only.
    pub trait Sealed {}
    impl Sealed for super::NotNull {}
    impl Sealed for super::Null {}
    impl Sealed for super::Many {}
}

/// Whether a value may be missing: [`NotNull`], [`Null`] or [`Many`].
pub trait Nullity: sealed::Sealed + 'static {
    /// After a nullable key: `NotNull` becomes `Null`.
    type OrNull: Nullity;
    /// After a relation to many.
    type OrMany: Nullity;
    /// Either of two values may be missing (`a + b`).
    type Join<O: Nullity>: Nullity;
    /// Both must be missing (`COALESCE(a, b)`).
    type Meet<O: Nullity>: Nullity;
    /// What a value of type `T` is read as.
    type Read<T>;
    /// Whether the value may be missing: what an ordering by it says
    /// ([`OrderItem::nullable`]), for a cursor to place the nulls.
    const NULLABLE: bool;
}
impl Nullity for NotNull {
    const NULLABLE: bool = false;
    type OrNull = Null;
    type OrMany = Many;
    type Join<O: Nullity> = O;
    type Meet<O: Nullity> = NotNull;
    type Read<T> = T;
}
impl Nullity for Null {
    const NULLABLE: bool = true;
    type OrNull = Null;
    type OrMany = Many;
    type Join<O: Nullity> = O::OrNull;
    type Meet<O: Nullity> = O;
    type Read<T> = Option<T>;
}
impl Nullity for Many {
    const NULLABLE: bool = true;
    type OrNull = Many;
    type OrMany = Many;
    type Join<O: Nullity> = Many;
    type Meet<O: Nullity> = O::OrNull;
    type Read<T> = Option<T>;
}

/// A path that did not cross a relation to many, on which `IS NULL` means
/// one thing.
#[diagnostic::on_unimplemented(
    message = "`is_null` through a relation to many is ambiguous",
    label = "this path crossed a relation to many",
    note = "say which: `!rel().any(|r| r.col().is_not_null())` (no row has a value), or `rel().any(|r| r.col().is_null())` (some row has none)"
)]
pub trait Single: Nullity {}
impl Single for NotNull {}
impl Single for Null {}

/// A column type that can be summed, and what its sum is read as: the
/// engine widens integers, so the sum is converted to a known type.
pub trait Summable {
    /// The type the sum is read as.
    type Sum;
    /// The SQL type the sum is cast to.
    const CAST: &'static str;
}

impl Summable for i16 {
    type Sum = i64;
    const CAST: &'static str = "bigint";
}
impl Summable for i32 {
    type Sum = i64;
    const CAST: &'static str = "bigint";
}
impl Summable for i64 {
    type Sum = i64;
    const CAST: &'static str = "bigint";
}
impl Summable for f32 {
    type Sum = f64;
    const CAST: &'static str = "double precision";
}
impl Summable for f64 {
    type Sum = f64;
    const CAST: &'static str = "double precision";
}
impl Summable for crate::interval::Interval {
    type Sum = crate::interval::Interval;
    const CAST: &'static str = "interval";
}
impl<T: Summable> Summable for Option<T> {
    type Sum = T::Sum;
    const CAST: &'static str = T::CAST;
}

/// A column type that can be averaged, and what its average is read as:
/// a number's is a `double precision`, an interval's an interval.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no average",
    label = "not a number nor an interval"
)]
pub trait Averaged {
    /// The type the average is read as.
    type Avg;
    /// The SQL type the average is cast to.
    const CAST: &'static str;
}

macro_rules! averaged_as_float {
    ($($ty:ty),*) => {$(
        impl Averaged for $ty {
            type Avg = f64;
            const CAST: &'static str = "double precision";
        }
    )*};
}

averaged_as_float!(i16, i32, i64, f32, f64);

#[cfg(feature = "decimal")]
averaged_as_float!(rust_decimal::Decimal);

impl Averaged for crate::interval::Interval {
    type Avg = crate::interval::Interval;
    const CAST: &'static str = "interval";
}

/// A column of type `T` at the end of a path. `N` says whether its value
/// may be missing ([`Nullity`]): a nullable column or a nullable key on
/// the way is a `Path<T, Null>`, and is selected as an `Option<T>`. `T`
/// stays the column's type, so that it is compared and computed on as
/// one; `is_null` is refused through a relation to many ([`Single`]).
#[derive(Debug)]
pub struct Path<T, N = NotNull> {
    r: PathRef,
    /// The prefix a key column is sent with (`stor`), when its model has
    /// one: what a filter on it reads.
    prefix: Option<&'static str>,
    _t: PhantomData<fn() -> (T, N)>,
}

/// Any expression of type `T` (outer reference, CTE column, function),
/// and whether it may be null (`N`), as for [`Path`].
#[derive(Debug)]
pub struct Typed<T, N = NotNull> {
    e: Expr,
    _t: PhantomData<fn() -> (T, N)>,
}

// By hand: `derive(Clone)` would require `T: Clone`, for no reason.
impl<T, N> Clone for Path<T, N> {
    fn clone(&self) -> Self {
        Path {
            r: self.r.clone(),
            prefix: self.prefix,
            _t: PhantomData,
        }
    }
}
impl<T, N> Clone for Typed<T, N> {
    fn clone(&self) -> Self {
        Typed::new(self.e.clone())
    }
}

impl<T, N> Typed<T, N> {
    /// The expression itself: see [`Path::into_expr`].
    pub fn into_expr(self) -> Expr {
        self.e
    }

    /// This expression inside an SQL template, `{}` standing for it, giving
    /// a `U`: `CAST({} AS bigint)`. The template is part of the program,
    /// never user input.
    pub fn wrap<U>(self, template: &'static str) -> Typed<U, N> {
        Typed::new(Expr::Wrapped(template, Box::new(self.e)))
    }

    /// An expression, typed `T` by whoever builds it: a function of
    /// [`func`](crate::func), a template. Nothing checks the type.
    pub fn new(e: Expr) -> Self {
        Typed { e, _t: PhantomData }
    }

    /// This expression itself: what `Path::expr` gives a column, so that
    /// where a path is taken (`#[search(…)]`), an expression is too
    /// (`#[search(Model::tags().expr().wrap::<String>("CAST({} AS text)"))]`).
    pub fn expr(self) -> Typed<T, N> {
        self
    }

    /// The prefix a key's value is sent with: none for an expression
    /// (what a FilterSet's filter on it asks, as of a path).
    pub fn prefix(&self) -> Option<&'static str> {
        None
    }

    /// The same expression, said to be possibly null: for a template or
    /// a function that may give a null where its argument does not.
    pub fn nullable(self) -> Typed<T, Null> {
        Typed::new(self.e)
    }
}

impl<T: crate::TypedKey, N> Path<T, N> {
    /// A typed key's column as the raw key it holds (`Path<i64>` for a
    /// `Path<StationId>`): compared with what is not a station's key, or
    /// computed with (`Train::id().raw() * 100`), knowingly.
    pub fn raw(self) -> Path<T::Raw, N> {
        Path {
            r: self.r,
            prefix: self.prefix,
            _t: PhantomData,
        }
    }
}

impl<T: crate::TypedKey, N> Typed<T, N> {
    /// A typed key's expression as the raw key it holds.
    pub fn raw(self) -> Typed<T::Raw, N> {
        Typed::new(self.e)
    }
}

impl<T, N> Path<T, N> {
    /// The path as an expression. Its own method: a path of a number is
    /// an operand of every width of its kind, and the trait's would not
    /// know which is meant.
    pub fn into_expr(self) -> Expr {
        Expr::Col(self.r)
    }

    /// Names the output column.
    pub fn as_(self, alias: &str) -> Aliased<T, N> {
        self.expr().as_(alias)
    }

    pub(crate) fn into_path_ref(self) -> PathRef {
        self.r
    }

    /// The same path, read in the enclosing query (correlation).
    pub fn outer(self) -> Typed<T, N> {
        Typed::new(Expr::Outer(self.r))
    }

    /// The column as an expression, to apply a function or a template to it.
    pub fn expr(self) -> Typed<T, N> {
        Typed::new(Expr::Col(self.r))
    }

    /// The same column, said to be possibly null: for a helper or a trait
    /// that takes nullable columns and is given one that is not.
    pub fn nullable(self) -> Path<T, Null> {
        Path {
            r: self.r,
            prefix: self.prefix,
            _t: PhantomData,
        }
    }

    /// The prefix this key column is sent with, if its model has one.
    pub fn prefix(&self) -> Option<&'static str> {
        self.prefix
    }
}
