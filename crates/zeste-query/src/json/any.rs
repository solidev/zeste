//! [`JsonAny`]: the node of any JSON (`Json`, a `serde_json::Value`),
//! whose keys are not known: Django's `has_key` and its kin, a key's
//! text.

use super::node::Step;
use super::{JsonAt, JsonPaths};
use crate::expr::{Cond, Expr, Op};
use crate::path::{Null, Nullity, Typed};
use crate::value::Value;

/// A place in a column of any JSON: its keys are asked for by name.
#[derive(Debug, Clone)]
pub struct JsonAny<N>(JsonAt<serde_json::Value, N>);

impl JsonPaths for serde_json::Value {
    const TYPED: bool = false;
    type At<N: Nullity> = JsonAny<N>;
    fn node<N: Nullity>(at: JsonAt<Self, N>) -> JsonAny<N> {
        JsonAny(at)
    }
}

impl<N> std::ops::Deref for JsonAny<N> {
    type Target = JsonAt<serde_json::Value, N>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<N: Nullity> JsonAny<N> {
    /// The JSON object has `key` at its top level (`column ? 'key'`):
    /// Django's `has_key`.
    pub fn has_key(&self, key: &str) -> Cond {
        Cond::Cmp(
            self.0.json(),
            Op::HasKey,
            Expr::Lit(Value::Text(key.to_owned())),
        )
    }

    /// It has at least one of `keys` (`column ?| ARRAY[…]`): Django's
    /// `has_any_keys`. No key: nothing matches, as in Django.
    pub fn has_any_key<S: Into<String>>(&self, keys: impl IntoIterator<Item = S>) -> Cond {
        let keys = keys.into_iter().map(Into::into).collect();
        Cond::Cmp(
            self.0.json(),
            Op::HasAnyKey,
            Expr::Lit(Value::TextArray(keys)),
        )
    }

    /// The place at `keys` below this one, any JSON too, missing when a
    /// key is: `-> 'a' -> 'b'`.
    pub fn path<S: Into<String>>(&self, keys: impl IntoIterator<Item = S>) -> JsonAny<N::OrNull> {
        let mut at: JsonAt<serde_json::Value, N::OrNull> = self.0.retyped();
        for key in keys {
            at = at.step(Step::Param(key.into()));
        }
        JsonAny(at)
    }

    /// The text here (`->>`, `#>> '{}'` at the column's root): a text as
    /// it is, any other value as its JSON. To cast: `.text().cast::<i64>()`.
    pub fn text(&self) -> Typed<String, Null> {
        Typed::new(self.0.text())
    }

    /// The JSON here holds `value` (`@>`, at the column's root):
    /// `contains(json!({"kind": "a"}))`.
    pub fn contains(&self, value: serde_json::Value) -> Cond {
        self.0.contains_value(value)
    }

    /// The text at `key` of this object (`column ->> 'key'`); NULL when
    /// the key is absent.
    pub fn json_text(&self, key: &str) -> Typed<String, Null> {
        let at: JsonAt<String, Null> = self.0.step(Step::Param(key.to_owned()));
        Typed::new(at.text())
    }
}
