//! What `#[derive(Row)]` writes on: a struct whose fields say where their
//! columns come from, read as the rows of a query of one model.
//!
//! The derive writes `columns()`, a [`RowColumns`] whose rows are the
//! struct; each field's column goes through [`read_as`], which holds the
//! field's type to what the column gives ([`ReadAs`]); and [`RowOf`] for
//! the model the struct names, so that it is selected on a query of that
//! model only.

use std::marker::PhantomData;

use crate::expr::Expr;
use crate::meta::Navigable;
use crate::path::{
    Column, NotNull, Null, Nullity, Prefix, ReadAs, SelectItem, SelectList, Typed, Untyped,
};

/// The columns of a row type, in its fields' order: what
/// `StationSheet::columns()` gives. Selected, they make the query's rows
/// `R`s.
#[derive(Debug, Clone)]
pub struct RowColumns<R> {
    items: Vec<SelectItem>,
    _r: PhantomData<fn() -> R>,
}

impl<R> RowColumns<R> {
    /// For the derive, which writes the items from the fields.
    #[doc(hidden)]
    pub fn __new(items: Vec<SelectItem>) -> Self {
        RowColumns {
            items,
            _r: PhantomData,
        }
    }
}

impl<R> SelectList for RowColumns<R> {
    type Out = R;
    fn into_items(self) -> Vec<SelectItem> {
        self.items
    }
}

/// Rows that a query of `M` gives: a tuple of columns, or the model's
/// own rows, whatever the model; a `#[derive(Row)]` struct, only its
/// model's (`#[row(of = …)]`).
#[diagnostic::on_unimplemented(
    message = "`{Self}` reads the rows of a query of another model, not of `{M}`",
    label = "a row of another model",
    note = "a row says its model with `#[row(of = …)]`: select its columns on a query of that model"
)]
pub trait RowOf<M> {}

impl<M> RowOf<M> for Untyped {}

macro_rules! tuple_row_of {
    ($($name:ident),+) => {
        impl<M, $($name),+> RowOf<M> for ($($name,)+) {}
    };
}
tuple_row_of!(A);
tuple_row_of!(A, B);
tuple_row_of!(A, B, C);
tuple_row_of!(A, B, C, D);
tuple_row_of!(A, B, C, D, E);
tuple_row_of!(A, B, C, D, E, F);
tuple_row_of!(A, B, C, D, E, F, G);
tuple_row_of!(A, B, C, D, E, F, G, H);
tuple_row_of!(A, B, C, D, E, F, G, H, I);
tuple_row_of!(A, B, C, D, E, F, G, H, I, J);
tuple_row_of!(A, B, C, D, E, F, G, H, I, J, K);
tuple_row_of!(A, B, C, D, E, F, G, H, I, J, K, L);

/// A row's field of type `F` reading `column`: refused when the code
/// compiles if `F` does not read what the column gives ([`ReadAs`]), with
/// the sentence a tuple's element gets. Gives the column as an item of the
/// select list, and the prefix its key is sent with
/// ([`Column::key_prefix`]).
#[doc(hidden)]
pub fn read_as<F, C: Column>(column: C) -> (SelectItem, Option<&'static str>)
where
    F: ReadAs<C::Out>,
{
    let prefix = column.key_prefix();
    (column.into(), prefix)
}

/// A row's field written as a closure on the model's path
/// (`expr = |s| s.departures().count()`): called with the path the row's
/// columns are written from. The closure's parameter is typed by it.
#[doc(hidden)]
pub fn from_path<P, C>(path: &P, column: impl FnOnce(&P) -> C) -> C {
    column(path)
}

/// A row that describes a CTE's columns: their names, its fields', in
/// order, and a struct that reads them typed (`busy.c().station()`).
/// `#[derive(Row)]` writes it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not name a CTE's columns",
    label = "not a `#[derive(Row)]` struct",
    note = "select the columns of a `#[derive(Row)]` struct (`Busy::columns()`) for `Cte::of`, one without nested rows; or name the columns as text with `Cte::new`"
)]
pub trait CteRow {
    /// The columns read from a CTE: one method per field.
    type Columns;
    /// The columns' names, the fields', in order.
    const NAMES: &'static [&'static str];
    /// The columns its rows are read from (`Cte::rows`): all of them,
    /// unless the CTE keeps one of its own (a tree walk's `seen`).
    #[doc(hidden)]
    const READ: &'static [&'static str] = Self::NAMES;
    /// The columns of a read of the CTE under `alias`.
    #[doc(hidden)]
    fn columns_of(alias: &str) -> Self::Columns;
}

/// A column of a CTE read under `alias`, typed by its row's field.
#[doc(hidden)]
pub fn cte_column<T, N: Nullity>(alias: &str, col: &'static str) -> Typed<T, N> {
    Typed::new(Expr::Alias {
        alias: alias.to_owned(),
        col: col.to_owned(),
    })
}

/// A row without a model (`#[row(cte)]`) that reads the columns `Out`, a
/// tuple: one field per column, in order, each reading its column
/// ([`ReadAs`]).
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not read the columns `{Out}`",
    label = "not as many columns as the row has fields, or one of another type",
    note = "give the row's columns in its fields' order, each read by its field: a `T`, or an `Option<T>` when it may be null"
)]
pub trait Fits<Out> {}

/// No columns: what every type fits, so that `Fits` has two impls for a
/// row, and a tuple of another length is told with `Fits`' sentence, not
/// by a mismatch of the two tuples' types.
#[doc(hidden)]
pub enum Unfit {}

impl<R> Fits<Unfit> for R {}

// --- Nested rows ------------------------------------------------------------

/// A model's path struct (`RegionPath<N>`), wherever it stands: the model
/// it has got to, what is known of that row's absence, and the way there.
/// The `Model` derive implements it; a nested row (`#[row(nested = …)]`)
/// is written from it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a path to a model",
    label = "`nested` names a relation, not a column",
    note = "a nested row is read at the end of relations to one: `#[row(nested = region)]`, `#[row(nested = region.parent)]`"
)]
pub trait ModelPath {
    /// The model at the end of the path.
    type Model: Navigable;
    /// Whether there may be no row there: [`NotNull`], [`Null`] (a
    /// nullable key on the way) or [`Many`](crate::path::Many).
    type Nullity: Nullity;
    /// Where the path has got to.
    #[doc(hidden)]
    fn __at(&self) -> &Prefix;
}

/// A path along which there is always a row: a nested field may be the
/// row itself.
#[diagnostic::on_unimplemented(
    message = "a nested row behind a nullable key is an `Option`",
    label = "there may be no row at the end of this path",
    note = "write the field `Option<…>`: it is `None` when the key is null"
)]
pub trait Present: ToOne {}
impl Present for NotNull {}

/// A path that crossed no relation to many: a nested row is one row.
#[diagnostic::on_unimplemented(
    message = "a nested row is read through relations to one: this path crossed a relation to many",
    label = "a relation to many is not one row",
    note = "read the related rows with a query of their own, or through a serializer's nested field"
)]
pub trait ToOne: Nullity {}
impl ToOne for NotNull {}
impl ToOne for Null {}
