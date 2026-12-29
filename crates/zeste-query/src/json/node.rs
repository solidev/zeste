//! [`JsonAt`]: a place in a JSON column, the column and the keys from its
//! root. What every node holds, and what any node does (`is_null`,
//! `value`, `contains_json`, `eq`); the typed nodes are built on it.

use std::marker::PhantomData;

use super::{Json, JsonPaths};
use crate::expr::{Cond, Expr, Op, PathRef};
use crate::path::{Nullity, Path, Typed};
use crate::sql_type::SqlType;
use crate::value::Value;

/// One step from a JSON value to one of its parts.
#[derive(Debug, Clone)]
pub(crate) enum Step {
    /// A key of an object, written in the SQL (a key of a struct, known
    /// when the program is built): an expression index matches it.
    Key(&'static str),
    /// A key of an object given at run time (a map's), a parameter.
    Param(String),
    /// An element of a list, a parameter.
    Index(i64),
}

impl Step {
    /// The step as an expression: `'key'`, `CAST($1 AS text)`, `CAST($1
    /// AS integer)` (typed: PostgreSQL has `->` for both).
    fn expr(&self) -> Expr {
        match self {
            Step::Key(key) => Expr::Quoted(key),
            Step::Param(key) => Expr::Cast(Box::new(Expr::Lit(Value::Text(key.clone()))), "text"),
            Step::Index(i) => Expr::Cast(Box::new(Expr::Lit(Value::Int(*i))), "integer"),
        }
    }
}

/// A place in a JSON column holding a `T`, `N` whether it may be missing:
/// the column and the keys from its root. What a key of a struct, an
/// element of a list or a value of a map is reached as; each typed node
/// (`StatsAt<N>`, a list's, a map's) holds one, and gives its
/// methods by `Deref`.
pub struct JsonAt<T, N> {
    pub(crate) col: PathRef,
    pub(crate) steps: Vec<Step>,
    /// The SQL of the value Rust reads for a missing key
    /// (`#[serde(default)]`): `0`, `'[]'::jsonb`.
    pub(crate) default: Option<&'static str>,
    _t: PhantomData<fn() -> (T, N)>,
}

impl<T, N> Clone for JsonAt<T, N> {
    fn clone(&self) -> Self {
        JsonAt::new(self.col.clone(), self.steps.clone(), self.default)
    }
}

impl<T, N> std::fmt::Debug for JsonAt<T, N> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JsonAt")
            .field("column", &self.col.dotted())
            .field("steps", &self.steps)
            .finish()
    }
}

impl<T, N> JsonAt<T, N> {
    pub(crate) fn new(col: PathRef, steps: Vec<Step>, default: Option<&'static str>) -> Self {
        JsonAt {
            col,
            steps,
            default,
            _t: PhantomData,
        }
    }

    /// The root of the column `path`.
    pub fn column(path: Path<Json<T>, N>) -> Self {
        JsonAt::new(path.into_path_ref(), Vec::new(), None)
    }

    /// The same place, holding a `U` of nullity `M`.
    pub(crate) fn retyped<U, M>(&self) -> JsonAt<U, M> {
        JsonAt::new(self.col.clone(), self.steps.clone(), self.default)
    }

    /// One step further, holding a `U` of nullity `M`.
    pub(crate) fn step<U, M>(&self, step: Step) -> JsonAt<U, M> {
        let mut steps = self.steps.clone();
        steps.push(step);
        JsonAt::new(self.col.clone(), steps, None)
    }

    /// The prefix a key here is sent with: none (what a FilterSet's
    /// filter asks of a path; a typed key in JSON is read raw).
    #[doc(hidden)]
    pub fn prefix(&self) -> Option<&'static str> {
        None
    }

    /// Is this the column itself?
    pub(crate) fn is_root(&self) -> bool {
        self.steps.is_empty()
    }

    /// The JSON at this place: `"stats" -> 'storages_6m'`; with its
    /// default when it is missing.
    pub(crate) fn json(&self) -> Expr {
        let json = Expr::Json {
            base: Box::new(Expr::Col(self.col.clone())),
            steps: self.steps.iter().map(Step::expr).collect(),
            text: false,
        };
        self.or_default(json)
    }

    /// The text at this place, what a scalar is read from (`->>`).
    pub(crate) fn text(&self) -> Expr {
        Expr::Json {
            base: Box::new(Expr::Col(self.col.clone())),
            steps: self.steps.iter().map(Step::expr).collect(),
            text: true,
        }
    }

    /// `expr`, or the default where it is null (`COALESCE`).
    pub(crate) fn or_default(&self, expr: Expr) -> Expr {
        match self.default {
            Some(sql) => Expr::Func("COALESCE", vec![expr, Expr::Raw(sql)]),
            None => expr,
        }
    }

    /// The scalar here: its text cast to `T`'s SQL type (none for a
    /// text), its default where it is missing. What a scalar's
    /// [`JsonPaths`] node is.
    #[doc(hidden)]
    pub fn scalar(&self) -> Typed<T, N>
    where
        T: SqlType,
    {
        let text = self.text();
        let read = match T::SQL {
            "text" => text,
            sql => Expr::Cast(Box::new(text), sql),
        };
        Typed::new(self.or_default(read))
    }

    /// `value` as JSON with the keys from the root around it: `{"a":
    /// {"b": value}}`, what a containment at the column's root compares
    /// with. `None` when a step is a list's element (no object holds it).
    pub(crate) fn wrapped(&self, value: serde_json::Value) -> Option<serde_json::Value> {
        self.steps.iter().rev().try_fold(value, |inner, step| {
            let key = match step {
                Step::Key(key) => (*key).to_owned(),
                Step::Param(key) => key.clone(),
                Step::Index(_) => return None,
            };
            Some(serde_json::Value::Object(
                [(key, inner)].into_iter().collect(),
            ))
        })
    }

    /// The JSON here holds `value` (`@>`), written at the column's root
    /// when it can be (`"stats" @> '{"a": [12]}'`): what a GIN index on
    /// the column serves.
    pub(crate) fn contains_value(&self, value: serde_json::Value) -> Cond {
        match self.wrapped(value.clone()) {
            Some(whole) => Cond::Cmp(
                Expr::Col(self.col.clone()),
                Op::Contains,
                Expr::Lit(Value::Json(whole)),
            ),
            None => Cond::Cmp(self.json(), Op::Contains, Expr::Lit(Value::Json(value))),
        }
    }
}

impl<T, N: Nullity> JsonAt<T, N> {
    /// Nothing here: the column is `NULL`, or, below it, the key is
    /// missing or holds JSON's `null` (what Rust reads as `None`).
    pub fn is_null(&self) -> Cond {
        match self.is_root() {
            true => Cond::IsNull(Expr::Col(self.col.clone()), true),
            false => Cond::Cmp(self.null_or_json(), Op::Eq, json_null()),
        }
    }

    /// Something here: [`is_null`](Self::is_null)'s contrary.
    pub fn is_not_null(&self) -> Cond {
        match self.is_root() {
            true => Cond::IsNull(Expr::Col(self.col.clone()), false),
            false => Cond::Cmp(self.null_or_json(), Op::Ne, json_null()),
        }
    }

    /// `COALESCE(<here>, 'null'::jsonb)`: a missing key and a `null` alike.
    fn null_or_json(&self) -> Expr {
        Expr::Func("COALESCE", vec![self.json(), json_null()])
    }

    /// The JSON here, selected or compared as a `Json<T>`: `"stats" ->
    /// 'families'`.
    pub fn value(&self) -> Typed<Json<T>, N> {
        Typed::new(self.json())
    }

    /// The JSON here holds `value`, any JSON (`@>`), written at the
    /// column's root: `contains_json(json!({"path": "/in"}))`.
    pub fn contains_json(&self, value: serde_json::Value) -> Cond {
        self.contains_value(value)
    }

    /// The JSON here is `value` (`=`), as serde writes it.
    pub fn eq(&self, value: impl Into<Json<T>>) -> Cond
    where
        T: serde::Serialize,
    {
        let value = crate::value::ToValue::to_value(value.into());
        Cond::Cmp(self.json(), Op::Eq, Expr::Lit(value))
    }
}

/// JSON's `null`, `'null'::jsonb`.
fn json_null() -> Expr {
    Expr::Raw("'null'::jsonb")
}

/// What a key of `T` gives: `T`'s node, along the keys so far.
// `#[doc(hidden)]`: what `#[derive(JsonPaths)]` calls, kept out of
// rust-analyzer's completion, where a node offers its keys only.
impl<T, N: Nullity> JsonAt<T, N> {
    /// The key `key` of this object, holding a `U`: `U`'s node, missing
    /// when this one is.
    #[doc(hidden)]
    pub fn key<U: JsonPaths>(&self, key: &'static str) -> U::At<N> {
        U::node(self.step(Step::Key(key)))
    }

    /// The key `key`, holding a `U` that serde reads as `U::default()`
    /// when it is missing (`#[serde(default)]`): read so in SQL too
    /// (`COALESCE(…, 0)`), so never missing.
    #[doc(hidden)]
    pub fn key_or<U: JsonPaths + super::JsonDefault>(&self, key: &'static str) -> U::At<N> {
        let mut at: JsonAt<U, N> = self.step(Step::Key(key));
        at.default = Some(U::SQL_DEFAULT);
        U::node(at)
    }

    /// The key `key`, holding a `U` that may be missing (its default is
    /// a function's, which SQL does not know: `#[serde(default = "f")]`).
    #[doc(hidden)]
    pub fn key_null<U: JsonPaths>(&self, key: &'static str) -> U::At<N::OrNull> {
        U::node(self.step(Step::Key(key)))
    }

    /// The same place, its keys at the same level as this struct's
    /// (`#[serde(flatten)]`).
    #[doc(hidden)]
    pub fn flattened<U: JsonPaths>(&self) -> U::At<N> {
        U::node(self.retyped())
    }
}
