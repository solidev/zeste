//! A model's object as the writes that take it whole see it: its insert,
//! its update of some columns, the value of each column ([`Object`]); the
//! model's uniques ([`Unique`], the enum `<Model>Unique` the derive
//! writes), its columns ([`ColumnOf`], the enum `<Model>Column`), and what
//! an upsert matches a row by ([`By`]: a unique, or columns); the element
//! types of its array columns a bulk write sends as text (`arrays.rs`).
//!
//! Each is the model's own type: another model's unique or column does
//! not compile, with a sentence that names both models.

mod arrays;

pub use arrays::{ArrayText, ArrayTexts};

use crate::expr::Expr;
use crate::key::Keyed;
use crate::meta::Model;
use crate::path::Operand;
use crate::query::{Insert, Update};
use crate::writes::ModelWrites;

/// An object of a model with a key, as its writes see it: what the
/// `Model` derive implements, beside `insert`, `save` and `update`.
pub trait Object: Keyed + ModelWrites + Sized {
    /// The enum of the columns an update writes (`StationColumn`).
    type Column: ColumnOf<Self> + Eq + 'static;
    /// The enum of its uniques (`StationUnique`).
    type Unique: Unique<Self>;
    /// The element types of its array columns, a tuple (`(String,)` for a
    /// `Vec<String>`): a bulk write asks that each be written as text
    /// ([`ArrayTexts`]).
    type Arrays;

    /// The column's name in the table.
    fn column_name(column: Self::Column) -> &'static str;

    /// The insert of this object: every column it writes (not the key,
    /// but a manual one), before the model's behaviours.
    fn insert_of(&self) -> Insert<Self>;

    /// The update of these columns of this object, before the model's
    /// behaviours, without its condition.
    fn update_of(&self, columns: &[Self::Column]) -> Update<Self>;

    /// The value this object holds for `column`, the key included: `None`
    /// for a column it does not write (generated, read through SQL) or
    /// that is not the model's.
    fn value_of(&self, column: &str) -> Option<Expr>;
}

/// A unique of the model `M`: its key, a `#[column(unique)]`, a
/// `#[unique(on(..))]`. The derive writes their enum, `<Model>Unique`,
/// one variant each (`StorageZoneUnique::StorageIdKind`).
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a unique of `{M}`",
    label = "a conflict target is one of the model's uniques",
    note = "the uniques of `{M}` are its key, its `#[column(unique)]` and its `#[unique(on(..))]`: the enum `{M}Unique`"
)]
pub trait Unique<M: Model>: Copy {
    /// Its columns, in order.
    fn columns(self) -> &'static [&'static str];
    /// The condition of a partial unique index (`where = "…"`).
    fn condition(self) -> Option<&'static str>;
    /// Two NULLs are the same value in it (`nulls_not_distinct`).
    fn nulls_equal(self) -> bool;
}

/// A column of the model `M` that its writes name: the enum
/// `<Model>Column`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a column of `{M}`",
    label = "a column of another model, or not a column",
    note = "the columns of `{M}` its writes name are the enum `{M}Column`"
)]
pub trait ColumnOf<M: Object>: Copy {
    /// The column, as the model's own enum.
    fn column(self) -> M::Column;
}

/// What an upsert (`get_or_create`, `update_or_create`) finds its row
/// by: one of the model's uniques (`StationUnique::Code`), or columns of
/// the model whose values the row must have (`&[StationColumn::City]`,
/// Django's lookup). Either way, the values are the object's.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a unique nor columns of `{M}`",
    label = "what the row is found by",
    note = "a variant of `{M}Unique`, or a slice of `{M}Column`s"
)]
pub trait By<M: Object> {
    /// What it is, without its types.
    fn matched(self) -> Match;
}

/// What a row is found by, without its types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Match {
    /// A unique: an `ON CONFLICT` can target it.
    Unique {
        /// Its columns, in order.
        columns: &'static [&'static str],
        /// The condition of a partial unique index.
        condition: Option<&'static str>,
        /// Two NULLs are the same value in it.
        nulls_equal: bool,
    },
    /// Columns: the row is looked for, as Django does.
    Columns(Vec<&'static str>),
}

impl Match {
    /// The match of a unique.
    pub fn unique<M: Model>(unique: impl Unique<M>) -> Match {
        Match::Unique {
            columns: unique.columns(),
            condition: unique.condition(),
            nulls_equal: unique.nulls_equal(),
        }
    }

    /// The columns it compares.
    pub fn columns(&self) -> Vec<&'static str> {
        match self {
            Match::Unique { columns, .. } => columns.to_vec(),
            Match::Columns(columns) => columns.clone(),
        }
    }
}

impl<M: Object, C: ColumnOf<M>> By<M> for &[C] {
    fn matched(self) -> Match {
        Match::Columns(self.iter().map(|c| M::column_name(c.column())).collect())
    }
}

impl<M: Object, C: ColumnOf<M>, const N: usize> By<M> for &[C; N] {
    fn matched(self) -> Match {
        By::<M>::matched(self.as_slice())
    }
}

/// The value `value` as an operand of `column`'s type: what the derive's
/// [`Object::value_of`] writes for each column.
#[doc(hidden)]
pub fn operand<T, N>(column: impl crate::IntoColumn<T, N>, value: impl Operand<T>) -> Expr {
    let _ = column;
    value.into_expr()
}
