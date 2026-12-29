//! [`JsonMap`]: the node of a map held in a JSON column (`BTreeMap<K,
//! V>`, `HashMap<K, V>`), its keys [`JsonKey`]s given at run time.

use std::collections::{BTreeMap, HashMap};

use super::node::Step;
use super::{JsonAt, JsonDefault, JsonPaths};
use crate::expr::{Cond, Expr, Op};
use crate::path::{Nullity, Typed};
use crate::value::Value;

/// A type that keys a JSON object: written as its text (a text, an
/// integer, a typed key, a choice's value). What a map held in a JSON
/// column is keyed by; `#[derive(TextChoices)]` writes it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot key a map held in a JSON column",
    label = "not a text, an integer, a typed key or a choice",
    note = "a JSON object's keys are texts: a map in a JSON column is keyed by texts, integers, typed keys or choices (`#[derive(TextChoices)]`)"
)]
pub trait JsonKey {
    /// The key's text, as serde writes it in the object.
    fn key_text(&self) -> String;
}

impl JsonKey for String {
    fn key_text(&self) -> String {
        self.clone()
    }
}

macro_rules! integer_keys {
    ($($ty:ty),*) => {$(
        impl JsonKey for $ty {
            fn key_text(&self) -> String {
                self.to_string()
            }
        }
    )*};
}

integer_keys!(i16, i32, i64, u16, u32, u64);

/// A place holding a map of `K` to `V` in a JSON column.
#[derive(Debug, Clone)]
pub struct JsonMap<K, V, N>(JsonAt<BTreeMap<K, V>, N>);

impl<K, V, N> std::ops::Deref for JsonMap<K, V, N> {
    type Target = JsonAt<BTreeMap<K, V>, N>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<K: JsonKey, V, N: Nullity> JsonMap<K, V, N> {
    /// The value at `key`, missing when the key is: Django's `gammes__1G`
    /// (`"gammes" -> CAST($1 AS text)`).
    pub fn get(&self, key: impl Into<K>) -> V::At<N::OrNull>
    where
        V: JsonPaths,
    {
        V::node(self.0.step(Step::Param(key.into().key_text())))
    }

    /// It has `key` (`?`): Django's `has_key`.
    pub fn has_key(&self, key: impl Into<K>) -> Cond {
        let key = Value::Text(key.into().key_text());
        Cond::Cmp(self.0.json(), Op::HasKey, Expr::Lit(key))
    }

    /// It has one of `keys` at least (`?|`): Django's `has_any_keys`. No
    /// key, nothing matches.
    pub fn has_any_key(&self, keys: impl IntoIterator<Item = K>) -> Cond {
        Cond::Cmp(self.0.json(), Op::HasAnyKey, texts(keys))
    }

    /// It has every one of `keys` (`?&`): Django's `has_keys`.
    pub fn has_all_keys(&self, keys: impl IntoIterator<Item = K>) -> Cond {
        Cond::Cmp(self.0.json(), Op::HasAllKeys, texts(keys))
    }
}

impl<K, V, N: Nullity> JsonMap<K, V, N> {
    /// It has no key (`= '{}'::jsonb`).
    pub fn is_empty(&self) -> Cond {
        Cond::Cmp(self.0.json(), Op::Eq, Expr::Raw("'{}'::jsonb"))
    }

    /// How many keys it has.
    pub fn len(&self) -> Typed<i64, N> {
        let count = "(SELECT count(*) FROM jsonb_object_keys({}))";
        Typed::new(Expr::Wrapped(count, Box::new(self.0.json())))
    }
}

/// `keys` as an array of texts, one parameter.
fn texts<K: JsonKey>(keys: impl IntoIterator<Item = K>) -> Expr {
    Expr::Lit(Value::TextArray(
        keys.into_iter().map(|k| k.key_text()).collect(),
    ))
}

impl<K: JsonKey, V> JsonPaths for BTreeMap<K, V> {
    type At<N: Nullity> = JsonMap<K, V, N>;
    fn node<N: Nullity>(at: JsonAt<Self, N>) -> JsonMap<K, V, N> {
        JsonMap(at)
    }
}

impl<K: JsonKey, V, S> JsonPaths for HashMap<K, V, S> {
    type At<N: Nullity> = JsonMap<K, V, N>;
    fn node<N: Nullity>(at: JsonAt<Self, N>) -> JsonMap<K, V, N> {
        JsonMap(at.retyped())
    }
}

impl<K, V> JsonDefault for BTreeMap<K, V> {
    const SQL_DEFAULT: &'static str = "'{}'::jsonb";
}

impl<K, V, S> JsonDefault for HashMap<K, V, S> {
    const SQL_DEFAULT: &'static str = "'{}'::jsonb";
}
