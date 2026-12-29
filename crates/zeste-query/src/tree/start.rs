//! Where a walk starts: [`Start`], keys, a query's keys or another walk's,
//! made from what [`TreeStart`] accepts.

use super::{Ancestry, Subtree, raw_key};
use crate::expr::Cond;
use crate::key::Keyed;
use crate::meta::Model;
use crate::query::Select;

/// Where a walk of a tree starts: some rows' keys, the keys a sub-query
/// gives, or the rows a condition matches.
#[derive(Debug, Clone)]
pub enum Start {
    /// These keys, as values of the query: any type of key (an integer,
    /// a `Uuid`, a text, a typed key).
    Keys(Vec<crate::Expr>),
    /// The keys a sub-query selects.
    Select(Box<Select>),
    /// The rows a condition matches.
    Where(Cond),
}

/// Some rows' keys: raw keys (`i64`s, `Uuid`s…), or the typed keys of a
/// model.
impl<K: crate::Key> From<Vec<K>> for Start {
    fn from(ids: Vec<K>) -> Start {
        Start::Keys(
            ids.into_iter()
                .map(crate::path::Operand::into_expr)
                .collect(),
        )
    }
}

impl<K: crate::Key> From<K> for Start {
    fn from(id: K) -> Start {
        Start::from(vec![id])
    }
}

impl<Out> From<crate::query::Selected<Out>> for Start {
    fn from(selected: crate::query::Selected<Out>) -> Start {
        Start::from(Select::from(selected))
    }
}

impl From<Select> for Start {
    fn from(select: Select) -> Start {
        Start::Select(Box::new(select))
    }
}

impl<M: Keyed> From<Subtree<M>> for Start {
    fn from(walk: Subtree<M>) -> Start {
        Start::Select(Box::new(walk.into()))
    }
}

impl<M: Keyed> From<Ancestry<M>> for Start {
    fn from(walk: Ancestry<M>) -> Start {
        Start::Select(Box::new(walk.into()))
    }
}

/// Where a walk of `M`'s tree may start, as `M::subtree(..)` and
/// `M::ancestry(..)` take it: `M`'s keys (its own type, or the raw key it
/// holds: [`KeyFor`](crate::KeyFor)), one or a `Vec` of them, which the
/// `Model` derive implements for the model; another walk of `M`; a query
/// that selects `M`'s keys; or a [`Select`], unchecked. Another table's
/// keys, or a walk of another tree, are not.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not where a walk of `{M}` starts",
    label = "a key of another table, or a walk of another tree",
    note = "a walk starts from the model's keys (its own, or raw ones: `3`, `vec![1, 5]`), another walk of the same model, or a query selecting its keys"
)]
pub trait TreeStart<M> {
    /// Where the walk starts.
    fn into_start(self) -> Start;
}

impl<M> TreeStart<M> for Select {
    fn into_start(self) -> Start {
        Start::from(self)
    }
}

/// A query selecting a column of `M`'s keys, nullable or not (the rows
/// without one start nothing).
impl<M: crate::Keyed, C: SelectedKey<crate::KeyOf<M>>> TreeStart<M>
    for crate::query::Selected<(C,)>
{
    fn into_start(self) -> Start {
        Start::from(self)
    }
}

/// What a selected column may hold for a walk starting from keys `K`:
/// `K`, the raw key it holds (implemented beside `Id`), or either
/// nullable. Another table's typed key is not.
#[diagnostic::on_unimplemented(
    message = "a column of `{Self}` does not hold `{K}`s",
    label = "a column of another table's keys, or not of keys",
    note = "a walk starts from a query selecting the model's keys (its own, raw ones, or a nullable column of either)"
)]
pub trait SelectedKey<K> {}

impl<K: crate::Key> SelectedKey<K> for K {}

impl<K: crate::Key> SelectedKey<K> for Option<K> {}

impl<M: Keyed> TreeStart<M> for Subtree<M> {
    fn into_start(self) -> Start {
        Start::from(self)
    }
}

impl<M: Keyed> TreeStart<M> for Ancestry<M> {
    fn into_start(self) -> Start {
        Start::from(self)
    }
}

impl Start {
    /// The condition on the model's own rows that picks the starting rows.
    pub(super) fn cond<M: Model>(self) -> Cond {
        match self {
            Start::Keys(keys) if keys.is_empty() => Cond::Const(false),
            Start::Keys(keys) => Cond::In(raw_key::<M>().into_expr(), keys),
            Start::Select(select) => raw_key::<M>().in_sub(*select),
            Start::Where(cond) => cond,
        }
    }
}
