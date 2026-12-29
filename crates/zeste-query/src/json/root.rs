//! [`JsonRoot`]: what a JSON column's function gives
//! (`ProviderMapping::stats()`), its type's node by `Deref`, and the
//! column itself where a column is written or selected ([`IntoColumn`]).

use super::{Json, JsonAt, JsonPaths};
use crate::expr::Cond;
use crate::path::{Column, Nullity, OrderItem, Path, SelectItem, SelectList, Typed};

/// A JSON column, from a model's function: `T`'s node by `Deref`
/// (`ProviderMapping::stats().billitems_6m()`), and the column where one
/// is written (`Update::set`, `Insert::value`: [`IntoColumn`]) or
/// selected.
pub struct JsonRoot<T: JsonPaths, N: Nullity> {
    path: Path<Json<T>, N>,
    node: T::At<N>,
}

impl<T: JsonPaths, N: Nullity> JsonRoot<T, N> {
    /// The node of the column `path`: what the `Model` derive writes.
    pub fn new(path: Path<Json<T>, N>) -> Self {
        let node = T::node(JsonAt::column(path.clone()));
        JsonRoot { path, node }
    }

    /// The column itself, as a path.
    pub fn path(&self) -> Path<Json<T>, N> {
        self.path.clone()
    }

    fn at(&self) -> JsonAt<T, N> {
        JsonAt::column(self.path.clone())
    }

    /// The whole column, ascending (`ORDER BY "data"`).
    pub fn asc(&self) -> OrderItem {
        self.path.clone().asc()
    }

    /// The whole column, descending.
    pub fn desc(&self) -> OrderItem {
        self.path.clone().desc()
    }

    /// The column is `NULL` (an `Option<Json<T>>`'s `None`).
    pub fn is_null(&self) -> Cond {
        self.at().is_null()
    }

    /// The column is not `NULL`.
    pub fn is_not_null(&self) -> Cond {
        self.at().is_not_null()
    }

    /// The column's value, as an expression of `Json<T>`.
    pub fn value(&self) -> Typed<Json<T>, N> {
        self.at().value()
    }

    /// The column holds `value`, any JSON (`"stats" @> $1`).
    pub fn contains_json(&self, value: serde_json::Value) -> Cond {
        self.at().contains_json(value)
    }

    /// The column is `value` (`=`).
    pub fn eq(&self, value: impl Into<Json<T>>) -> Cond
    where
        T: serde::Serialize,
    {
        self.at().eq(value)
    }
}

// By hand: the node is rebuilt, whatever it is.
impl<T: JsonPaths, N: Nullity> Clone for JsonRoot<T, N> {
    fn clone(&self) -> Self {
        JsonRoot::new(self.path.clone())
    }
}

impl<T: JsonPaths, N: Nullity> std::fmt::Debug for JsonRoot<T, N> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let column = self.path.clone().into_path_ref().dotted();
        f.debug_tuple("JsonRoot").field(&column).finish()
    }
}

impl<T: JsonPaths, N: Nullity> std::ops::Deref for JsonRoot<T, N> {
    type Target = T::At<N>;
    fn deref(&self) -> &T::At<N> {
        &self.node
    }
}

/// A column a write sets: a path, or a JSON column's [`JsonRoot`].
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a column of type `{T}`",
    label = "not a column a write sets",
    note = "a write sets a column: a model's function (`Station::name()`), a JSON column's (`Mapping::stats()`), never a key inside a JSON column"
)]
pub trait IntoColumn<T, N> {
    /// The column, as a path.
    fn into_column(self) -> Path<T, N>;
}

impl<T, N> IntoColumn<T, N> for Path<T, N> {
    fn into_column(self) -> Path<T, N> {
        self
    }
}

impl<T: JsonPaths, N: Nullity> IntoColumn<Json<T>, N> for JsonRoot<T, N> {
    fn into_column(self) -> Path<Json<T>, N> {
        self.path
    }
}

/// The type a JSON column holds (`T` of `Json<T>`): what the `Model`
/// derive's node of the column is of.
pub trait JsonColumn {
    /// `T`.
    type Inner: JsonPaths;
}

impl<T: JsonPaths> JsonColumn for Json<T> {
    type Inner = T;
}

impl<T: JsonPaths, N: Nullity> From<JsonRoot<T, N>> for SelectItem {
    fn from(root: JsonRoot<T, N>) -> SelectItem {
        root.path.into()
    }
}

impl<T: JsonPaths, N: Nullity> Column for JsonRoot<T, N> {
    type Out = N::Read<Json<T>>;
}

impl<T: JsonPaths, N: Nullity> SelectList for JsonRoot<T, N> {
    type Out = (N::Read<Json<T>>,);
    fn into_items(self) -> Vec<SelectItem> {
        vec![self.into()]
    }
}
