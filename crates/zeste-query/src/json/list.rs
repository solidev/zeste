//! [`JsonList`]: the node of a list held in a JSON column (`Vec<E>`,
//! `BTreeSet<E>`): containment written at the column's root, its length,
//! an element's node.

use std::collections::BTreeSet;

use super::node::Step;
use super::{JsonAt, JsonDefault, JsonPaths};
use crate::expr::{Cond, Expr, Op};
use crate::path::{Nullity, Typed};

/// A place holding a list of `E` in a JSON column: `contains` and
/// `overlaps` take `E`s (a storage's key, not a number), written by serde.
#[derive(Debug, Clone)]
pub struct JsonList<E, N>(JsonAt<Vec<E>, N>);

impl<E, N> std::ops::Deref for JsonList<E, N> {
    type Target = JsonAt<Vec<E>, N>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<E: serde::Serialize, N: Nullity> JsonList<E, N> {
    /// The list holds every one of `items` (`"stats" @>
    /// '{"storages_6m": [12, 14]}'`): Django's `__contains=[12, 14]`.
    pub fn contains(&self, items: impl JsonItems<E>) -> Cond {
        self.0.contains_value(list(items))
    }

    /// The list holds one of `items` at least: one containment per item
    /// (each served by a GIN index), `OR`-ed; no item, nothing matches.
    pub fn overlaps(&self, items: impl JsonItems<E>) -> Cond {
        let each: Vec<Cond> = items
            .json_items()
            .into_iter()
            .map(|item| self.0.contains_value(list([item])))
            .collect();
        match each.is_empty() {
            true => Cond::Const(false),
            false => Cond::Or(each),
        }
    }
}

impl<E, N: Nullity> JsonList<E, N> {
    /// How many elements it has (`jsonb_array_length`).
    pub fn len(&self) -> Typed<i64, N> {
        let length = Expr::Func("jsonb_array_length", vec![self.0.json()]);
        Typed::new(Expr::Cast(Box::new(length), "bigint"))
    }

    /// It has no element (`= '[]'::jsonb`).
    pub fn is_empty(&self) -> Cond {
        Cond::Cmp(self.0.json(), Op::Eq, Expr::Raw("'[]'::jsonb"))
    }

    /// The element at `index` (from 0), missing past the end: Django's
    /// `storages__0`.
    pub fn at(&self, index: i64) -> E::At<N::OrNull>
    where
        E: JsonPaths,
    {
        E::node(self.0.step(Step::Index(index)))
    }
}

/// `items` as a JSON list, as serde writes them. A value serde cannot
/// write (a map keyed by a struct) is JSON's `null`, which no list holds.
fn list<E: serde::Serialize>(items: impl JsonItems<E>) -> serde_json::Value {
    let items: Vec<E> = items.json_items();
    serde_json::to_value(items).unwrap_or(serde_json::Value::Null)
}

/// What a list of `E` is compared with: `E`s (an array, a `Vec`, an
/// `Option`, any iterator of them).
#[diagnostic::on_unimplemented(
    message = "these are not values of the JSON list's type: a list of one type is compared with values of that type only",
    label = "not of the list's type",
    note = "a list of one model's keys (`Vec<StorageId>`) holds that model's keys: another's does not compile"
)]
pub trait JsonItems<E> {
    /// The items.
    fn json_items(self) -> Vec<E>;
}

#[diagnostic::do_not_recommend]
impl<E, I: IntoIterator<Item = E>> JsonItems<E> for I {
    fn json_items(self) -> Vec<E> {
        self.into_iter().collect()
    }
}

impl<E> JsonPaths for Vec<E> {
    type At<N: Nullity> = JsonList<E, N>;
    fn node<N: Nullity>(at: JsonAt<Self, N>) -> JsonList<E, N> {
        JsonList(at)
    }
}

impl<E> JsonPaths for BTreeSet<E> {
    type At<N: Nullity> = JsonList<E, N>;
    fn node<N: Nullity>(at: JsonAt<Self, N>) -> JsonList<E, N> {
        JsonList(at.retyped())
    }
}

impl<E> JsonDefault for Vec<E> {
    const SQL_DEFAULT: &'static str = "'[]'::jsonb";
}

impl<E> JsonDefault for BTreeSet<E> {
    const SQL_DEFAULT: &'static str = "'[]'::jsonb";
}
