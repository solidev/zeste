//! Rows read inside another row: what `#[row(nested = …)]` writes on.
//!
//! A nested row (`region: RegionBrief`) is read in the same query as the
//! row that holds it: its columns are written from the path to its model
//! (`Station::region()`), which joins the tables, and appended to the
//! select list; its fields are read from where they start. Behind a
//! nullable key it is an `Option`, and a column says whether the row is
//! there: its key is not null.

use zeste_query::{Expr, Model, ModelPath, Prefix, Present, SelectItem, ToOne};

use super::row::{FromRow, Row, get};
use crate::Error;

/// A `#[derive(Row)]` struct of a model (`#[row(of = …)]`), which can be
/// read inside another row: its columns are written from the path it is
/// given, and it says how many there are.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a row that can be nested",
    label = "not a `#[derive(Row)]` struct of a model",
    note = "a nested field is a struct that derives `Row` with `#[row(of = Model)]`, or an `Option` of one"
)]
pub trait NestedRow: FromRow {
    /// How many columns it reads, its nested rows' included.
    const WIDTH: usize;
    /// Its columns, written from `prefix`, a path to its model.
    #[doc(hidden)]
    fn __items_at(prefix: Prefix) -> Vec<SelectItem>;
}

/// A row that can be nested at the end of a path to `M`: a row of `M`
/// whose `expr`s, if any, are closures on its path. The derive implements
/// it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a row of `{M}`, the model this path leads to",
    label = "not a row of this model",
    note = "a nested row is a `#[derive(Row)]` struct of the model at the end of the relation: `#[row(of = {M})]`"
)]
pub trait Nests<M> {}

/// No models: what every type is a row of, so that `Nests` has more than
/// one impl for any type, and a row of another model (or a type that is no
/// row) is told with `Nests`' sentence, not by a mismatch of two models
/// that rustc inferred from the only impl.
#[doc(hidden)]
pub enum Elsewhere {}
#[doc(hidden)]
pub enum Nowhere {}

impl<R> Nests<Elsewhere> for R {}
impl<R> Nests<Nowhere> for R {}

/// A nested field read as the row itself (`region: RegionBrief`): its
/// columns, written from `path`. Refused when the code compiles where
/// there may be no row ([`Present`]), or the row is of another model
/// ([`Nests`]).
#[doc(hidden)]
pub fn columns<R, P>(path: P) -> Vec<SelectItem>
where
    P: ModelPath,
    P::Nullity: Present,
    R: NestedRow + Nests<P::Model>,
{
    R::__items_at(path.__at().clone())
}

/// A nested field read as an `Option` of the row
/// (`parent: Option<RegionBrief>`): whether the row is there (its key is
/// not null), then its columns. Refused through a relation to many
/// ([`ToOne`]).
#[doc(hidden)]
pub fn columns_or_none<R, P>(path: P) -> Vec<SelectItem>
where
    P: ModelPath,
    P::Nullity: ToOne,
    R: NestedRow + Nests<P::Model>,
{
    let prefix = path.__at().clone();
    let key: SelectItem = prefix.col::<()>(<P::Model as Model>::PK).into();
    let mut items = vec![SelectItem {
        expr: Expr::Wrapped("({} IS NOT NULL)", Box::new(key.expr)),
        alias: None,
    }];
    items.extend(R::__items_at(prefix));
    items
}

/// Reads a nested row from column `at`.
#[doc(hidden)]
pub fn read<R: NestedRow>(row: &Row, at: usize) -> Result<R, Error> {
    R::from_row(row, at)
}

/// Reads a nested row that may be missing from column `at`: whether it is
/// there, then its columns.
#[doc(hidden)]
pub fn read_or_none<R: NestedRow>(row: &Row, at: usize) -> Result<Option<R>, Error> {
    if get::<bool>(row, at)? {
        Ok(Some(R::from_row(row, at + 1)?))
    } else {
        Ok(None)
    }
}

/// The columns a nested field takes: its row's, and one more for an
/// `Option`.
#[doc(hidden)]
pub const fn width<R: NestedRow>(optional: bool) -> usize {
    R::WIDTH + optional as usize
}
