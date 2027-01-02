//! Reading rows.

use tokio_postgres::types::FromSql;

use zeste_query::{Model, Readable};

use crate::Error;

pub use tokio_postgres::Row;

/// Build a value from a row, reading from column `start` onwards. The
/// `Model` derive emits it: columns are read by position, in
/// `Model::COLUMNS` order.
pub trait FromRow: Sized {
    /// Reads the value from `row`, its first column at `start`.
    fn from_row(row: &Row, start: usize) -> Result<Self, Error>;
}

/// Build a model from a row that holds only some of its columns,
/// `present`, in that order from column `start`. A column that is not there
/// takes its type's default value: such a model is only for code that
/// reads the columns it asked for, as the serializers do.
///
/// The `Model` derive emits it, which is why a column's type implements
/// `Default`.
pub trait FromPartialRow: Sized {
    /// Reads the model from `row`: the columns of `present`, in
    /// `Model::COLUMNS` order from `start`; the others are defaults.
    fn from_partial_row(row: &Row, start: usize, present: &[&'static str]) -> Result<Self, Error>;
}

/// How the rows of a query are cut ([`zeste_query::Readable`]'s shape):
/// one value, or a model and what is read beside it
/// ([`Query::also`](zeste_query::Query::also)).
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{R}` cannot be read from a row",
    label = "not a row: a tuple of values, a model, or a struct that derives `Row`"
)]
pub trait Reads<R> {
    /// Reads the row.
    fn read(row: &Row) -> Result<R, Error>;
}

impl<R: FromRow> Reads<R> for zeste_query::Whole {
    fn read(row: &Row) -> Result<R, Error> {
        R::from_row(row, 0)
    }
}

impl<M: Model + FromRow, A: FromColumn> Reads<(M, A)> for zeste_query::ModelAndValue {
    fn read(row: &Row) -> Result<(M, A), Error> {
        Ok((M::from_row(row, 0)?, get(row, M::COLUMNS.len())?))
    }
}

impl<M: Model + FromRow, T: FromRow> Reads<(M, T)> for zeste_query::ModelAndTuple {
    fn read(row: &Row) -> Result<(M, T), Error> {
        Ok((M::from_row(row, 0)?, T::from_row(row, M::COLUMNS.len())?))
    }
}

/// What reads each row of `select`.
pub(super) fn reader<R, S>(_select: &S) -> fn(&Row) -> Result<R, Error>
where
    S: Readable<R, Shape: Reads<R>>,
{
    <S::Shape as Reads<R>>::read
}

/// The row itself, for values read later by position.
impl FromRow for Row {
    fn from_row(row: &Row, _start: usize) -> Result<Self, Error> {
        Ok(row.clone())
    }
}

/// A value that can be read from one column of a row.
pub trait FromColumn: for<'a> FromSql<'a> {}

impl<T: for<'a> FromSql<'a>> FromColumn for T {}

/// Reads column `index` of the row.
pub fn get<'a, T: FromSql<'a>>(row: &'a Row, index: usize) -> Result<T, Error> {
    Ok(row.try_get(index)?)
}

macro_rules! tuple_from_row {
    ($($name:ident : $offset:expr),+) => {
        impl<$($name: for<'a> FromSql<'a>),+> FromRow for ($($name,)+) {
            fn from_row(row: &Row, start: usize) -> Result<Self, Error> {
                Ok(($(get::<$name>(row, start + $offset)?,)+))
            }
        }
    };
}
tuple_from_row!(A: 0);
tuple_from_row!(A: 0, B: 1);
tuple_from_row!(A: 0, B: 1, C: 2);
tuple_from_row!(A: 0, B: 1, C: 2, D: 3);
tuple_from_row!(A: 0, B: 1, C: 2, D: 3, E: 4);
tuple_from_row!(A: 0, B: 1, C: 2, D: 3, E: 4, F: 5);
tuple_from_row!(A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6);
tuple_from_row!(A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6, H: 7);
tuple_from_row!(A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6, H: 7, I: 8);
tuple_from_row!(A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6, H: 7, I: 8, J: 9);
tuple_from_row!(A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6, H: 7, I: 8, J: 9, K: 10);
tuple_from_row!(A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6, H: 7, I: 8, J: 9, K: 10, L: 11);

/// A row of a walk down a tree, read from its CTE (`below.rows()`).
impl<M: zeste_query::Keyed> FromRow for zeste_query::tree::Descent<M>
where
    zeste_query::KeyOf<M>: for<'a> FromSql<'a>,
{
    fn from_row(row: &Row, start: usize) -> Result<Self, Error> {
        Ok(zeste_query::tree::Descent {
            start: get(row, start)?,
            key: get(row, start + 1)?,
            depth: get(row, start + 2)?,
            level: get(row, start + 3)?,
        })
    }
}

/// A row of a walk up a tree, read from its CTE (`up.rows()`).
impl<M: zeste_query::Keyed> FromRow for zeste_query::tree::Ascent<M>
where
    zeste_query::KeyOf<M>: for<'a> FromSql<'a>,
{
    fn from_row(row: &Row, start: usize) -> Result<Self, Error> {
        Ok(zeste_query::tree::Ascent {
            start: get(row, start)?,
            key: get(row, start + 1)?,
            parent: get(row, start + 2)?,
            height: get(row, start + 3)?,
        })
    }
}
