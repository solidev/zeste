//! What a query selects and orders by: [`SelectItem`], [`OrderItem`], a
//! [`Column`] named by [`Aliased`], and [`SelectList`], what `select(..)`
//! takes: one path or a tuple of them.

use std::marker::PhantomData;

use super::{Aggregate, NotNull, Nullity, Path, Typed};
use crate::expr::Expr;

impl<T, N> Typed<T, N> {
    /// Names the output column.
    pub fn as_(self, alias: &str) -> Aliased<T, N> {
        Aliased {
            item: SelectItem {
                expr: self.e,
                alias: Some(alias.to_owned()),
            },
            _t: PhantomData,
        }
    }
}

impl<T, N> Aggregate<T, N> {
    /// Names the output column.
    pub fn as_(self, alias: &str) -> Aliased<T, N> {
        Typed::new(self.into_expr()).as_(alias)
    }
}

/// One term of an `ORDER BY`.
#[derive(Debug, Clone)]
pub struct OrderItem {
    /// What the rows are ordered by.
    pub expr: Expr,
    /// Descending.
    pub desc: bool,
    /// The value may be null (the path's [`Nullity`]): where PostgreSQL
    /// puts the nulls matters to a cursor, which reads past them.
    pub nullable: bool,
    /// `NULLS FIRST` or `NULLS LAST` written out (`Some(true)`: first);
    /// `None` leaves PostgreSQL's default, last ascending and first
    /// descending, which this is always set to.
    pub nulls_first: Option<bool>,
}

impl OrderItem {
    /// `expr`, descending or not, null or not, the nulls where
    /// PostgreSQL puts them by default.
    pub fn new(expr: Expr, desc: bool, nullable: bool) -> OrderItem {
        OrderItem {
            expr,
            desc,
            nullable,
            nulls_first: None,
        }
    }

    /// The same term the other way, its nulls at the other end.
    pub fn reversed(mut self) -> OrderItem {
        self.desc = !self.desc;
        self.nulls_first = self.nulls_first.map(|first| !first);
        self
    }

    /// Its nulls last, whichever way it is read: `NULLS LAST`, ascending
    /// and descending (a resource's `?ordering=-name` keeps them last).
    /// Django's `F(..).asc(nulls_last=True)`.
    pub fn nulls_last(mut self) -> OrderItem {
        self.nulls_first = Some(false);
        self
    }

    /// Its nulls first, whichever way it is read: `NULLS FIRST`,
    /// ascending and descending. Django's `nulls_first=True`.
    pub fn nulls_first(mut self) -> OrderItem {
        self.nulls_first = Some(true);
        self
    }

    /// Its nulls placed in words, where PostgreSQL puts them by default
    /// (last ascending, first descending): the order of the indexes,
    /// said.
    pub fn nulls_explicit(mut self) -> OrderItem {
        if self.nullable {
            self.nulls_first = Some(self.desc);
        }
        self
    }
}

/// One column of a query's `SELECT`: an expression, under a name when it
/// has one.
#[derive(Debug, Clone)]
pub struct SelectItem {
    /// What is selected.
    pub expr: Expr,
    /// Its name (`AS …`).
    pub alias: Option<String>,
}

impl<T, N> From<Path<T, N>> for SelectItem {
    /// A column reached through hops comes out as `relation__column`.
    fn from(p: Path<T, N>) -> Self {
        let alias = (!p.r.hops.is_empty()).then(|| p.r.dotted());
        SelectItem {
            expr: Expr::Col(p.r),
            alias,
        }
    }
}

impl<T, N> From<Typed<T, N>> for SelectItem {
    fn from(t: Typed<T, N>) -> Self {
        SelectItem {
            expr: t.e,
            alias: None,
        }
    }
}

/// What a query selects, when nothing says its types: the model's own
/// columns (the default), or a `Vec<SelectItem>`. Its rows are read as
/// whatever the caller asks, unchecked.
#[derive(Debug, Clone, Copy)]
pub struct Untyped;

/// A column, or an expression, of a known type in a list of columns: a
/// path, an expression, either with a name (`as_`).
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a column nor an expression of a known type",
    label = "not something a query selects",
    note = "select a path (`Station::code()`) or an expression (`func::count()`, `Query::scalar(..)`); a value of Rust is not a column"
)]
pub trait Column: Into<SelectItem> {
    /// What it gives.
    type Out;
    /// The prefix its value is sent with, when it is a key whose model has
    /// one: what a `#[derive(Row)]` sends.
    fn key_prefix(&self) -> Option<&'static str> {
        None
    }
}

impl<T, N: Nullity> Column for Path<T, N> {
    type Out = N::Read<T>;
    fn key_prefix(&self) -> Option<&'static str> {
        self.prefix
    }
}

impl<T, N: Nullity> Column for Typed<T, N> {
    type Out = N::Read<T>;
}

impl<T, N: Nullity> Column for Aggregate<T, N> {
    type Out = N::Read<T>;
}

impl<T, N> From<Aggregate<T, N>> for SelectItem {
    fn from(aggregate: Aggregate<T, N>) -> Self {
        SelectItem {
            expr: aggregate.into_expr(),
            alias: None,
        }
    }
}

impl<T, N: Nullity> SelectList for Aggregate<T, N> {
    type Out = (N::Read<T>,);
    fn into_items(self) -> Vec<SelectItem> {
        vec![self.into()]
    }
}

impl<T, N: Nullity> Column for Aliased<T, N> {
    type Out = N::Read<T>;
}

/// A column or an expression under a name of its own (`as_`), its type
/// kept.
#[derive(Debug, Clone)]
pub struct Aliased<T, N = NotNull> {
    item: SelectItem,
    _t: PhantomData<fn() -> (T, N)>,
}

impl<T, N> From<Aliased<T, N>> for SelectItem {
    fn from(aliased: Aliased<T, N>) -> SelectItem {
        aliased.item
    }
}

/// A list of columns to select: a column, a tuple of columns of different
/// types, or a `Vec<SelectItem>`.
///
/// A column or a tuple says the types of the rows it gives ([`Out`]),
/// which the rows read are held to; a `Vec<SelectItem>` does not
/// ([`Untyped`]).
///
/// [`Out`]: SelectList::Out
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not what a query selects",
    label = "not a column, an expression, or a tuple of twelve of them at most",
    note = "for more than twelve, read the rows as a struct that derives `Row` (`.select(Sheet::columns())`); or give a `Vec<SelectItem>` (each `column.into()`), whose rows are read unchecked"
)]
pub trait SelectList {
    /// The types of a row: a tuple, one element per column.
    type Out;
    /// The columns, in order.
    fn into_items(self) -> Vec<SelectItem>;
}

impl SelectList for Vec<SelectItem> {
    type Out = Untyped;
    fn into_items(self) -> Vec<SelectItem> {
        self
    }
}

impl SelectList for SelectItem {
    type Out = Untyped;
    fn into_items(self) -> Vec<SelectItem> {
        vec![self]
    }
}

impl<T, N: Nullity> SelectList for Path<T, N> {
    type Out = (N::Read<T>,);
    fn into_items(self) -> Vec<SelectItem> {
        vec![self.into()]
    }
}

impl<T, N: Nullity> SelectList for Typed<T, N> {
    type Out = (N::Read<T>,);
    fn into_items(self) -> Vec<SelectItem> {
        vec![self.into()]
    }
}

impl<T, N: Nullity> SelectList for Aliased<T, N> {
    type Out = (N::Read<T>,);
    fn into_items(self) -> Vec<SelectItem> {
        vec![self.into()]
    }
}
