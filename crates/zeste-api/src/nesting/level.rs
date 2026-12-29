//! One level of a nested path: the parent resource a segment names, how
//! its key is read from the URL, filtered on and written into a child's
//! input (the derive's [`KeyedBy`] and [`KeyTo`], erased into [`Link`]
//! and [`Setter`]), and how the parent is checked visible
//! ([`visible`]: through its own resource's rules and mode).

use std::any::TypeId;
use std::sync::Arc;

use serde_json::Value;
use zeste_query::{Insert, Key, KeyOf, Keyed, Model, Path, Prefix, Query};

use super::Level;
use crate::auth::Ctx;
use crate::error::ApiError;
use crate::resource::{self, Resource, key_in_url};

/// A model keyed by `K`: what the `Model` derive says of each model, with
/// zeste's feature `nested-routes`. What `by = …` is checked against: its
/// column's type must be the parent model's key.
#[diagnostic::on_unimplemented(
    message = "`by` names no key to the parent's model `{Self}`",
    label = "this column holds no key of the parent's model",
    note = "`nested(under = …, by = column)`: the child's column that holds its parent's key, \
            typed as the parent model's key (`TrainId` for a `Train`)"
)]
pub trait KeyedBy<K>: Keyed<Key = K> {}

/// A column of a child that holds its parent's key: what `by = …` names.
/// Its type is the parent model's key, typed by its table (`TrainId`):
/// a key to another table, or a column that is no key, does not compile.
pub trait KeyTo<P: Keyed> {
    /// `query` restricted to the rows whose column holds `key`.
    fn filter<M: Model>(self, query: Query<M>, key: KeyOf<P>) -> Query<M>;
    /// `insert` giving the column `key`.
    fn set<M: Model>(self, insert: Insert<M>, key: KeyOf<P>) -> Insert<M>;
}

impl<P: KeyedBy<K>, K: Key, N> KeyTo<P> for Path<K, N> {
    fn filter<M: Model>(self, query: Query<M>, key: K) -> Query<M> {
        query.filter(self.eq(key))
    }

    fn set<M: Model>(self, insert: Insert<M>, key: K) -> Insert<M> {
        insert.value(self, key)
    }
}

/// `query` restricted to the rows whose `column` holds the parent's key
/// as the URL has it (`key`): `None` when it cannot be one of `P`'s.
/// What the derive's filter of a nesting calls.
pub fn filter<P: Keyed, M: Model, C: KeyTo<P>>(
    query: Query<M>,
    column: C,
    key: &str,
) -> Option<Query<M>> {
    Some(column.filter(query, key_in_url::<P>(key)?))
}

/// `insert` giving `column` the parent's key as the URL has it.
pub fn set<P: Keyed, M: Model, C: KeyTo<P>>(
    insert: Insert<M>,
    column: C,
    key: &str,
) -> Option<Insert<M>> {
    Some(column.set(insert, key_in_url::<P>(key)?))
}

/// The parent's key as a body sends it: with its prefix when its model
/// has one (as the URL has it), else the key's JSON.
pub fn parent_json<P: Keyed>(key: &str) -> Option<Value> {
    let parsed = key_in_url::<P>(key)?;
    Some(match P::PREFIX {
        Some(_) => Value::String(key.to_owned()),
        None => parsed.to_json(),
    })
}

/// The restriction of a child's query by its parent's key.
pub type Link<M> = fn(Query<M>, &str) -> Option<Query<M>>;

/// The parent's key given to a child's insert.
pub type Setter<M> = fn(Insert<M>, &str) -> Option<Insert<M>>;

impl std::fmt::Debug for Level {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Level")
            .field("path", &self.path)
            .field("segment", &self.segment)
            .field("resource", &self.name)
            .finish()
    }
}

fn key_schema<M: Keyed>() -> Value {
    match M::PREFIX {
        Some(prefix) => crate::keys::schema(prefix),
        None => <KeyOf<M> as Key>::schema(),
    }
}

/// The last segment of a type's name: `TrainResource`.
fn short(name: &'static str) -> &'static str {
    let name = name.split('<').next().unwrap_or(name);
    name.rsplit("::").next().unwrap_or(name)
}

impl Level {
    /// The resource `P` as a parent; `link` restricts it to the object of
    /// the level above, when it is itself nested.
    pub fn of<P: Resource>(link: Option<Link<P::Model>>) -> Level {
        Level {
            path: P::PATH,
            segment: "",
            table: <P::Model as Model>::TABLE,
            resource: TypeId::of::<P>(),
            name: short(std::any::type_name::<P>()),
            retrievable: P::rules().iter().any(|rule| match rule.actions {
                crate::Actions::All => true,
                crate::Actions::Only(names) => names.contains(&"retrieve"),
            }),
            check: Arc::new(move |ctx, key, outer| Box::pin(visible::<P>(ctx, key, outer, link))),
            prefix: <P::Model as Model>::PREFIX,
            schema: key_schema::<P::Model>,
        }
    }

    /// The path parameter of its segment, for the OpenAPI document.
    pub fn parameter(&self) -> Value {
        serde_json::json!({
            "name": self.segment,
            "in": "path",
            "required": true,
            "schema": (self.schema)(),
            "description": format!(
                "The key of the parent ({}): one the user may see, else a 404.",
                self.path
            ),
        })
    }
}

/// Whether the request may see the object `key` of `P`: read through
/// `P`'s rules (for `retrieve`) and its mode's query, inside the object
/// of the level above. A 404 otherwise, whatever the reason: a parent
/// that does not exist and one the user may not see are told apart by
/// no one.
async fn visible<P: Resource>(
    ctx: &Ctx,
    key: &str,
    outer: Option<&str>,
    link: Option<Link<P::Model>>,
) -> Result<(), ApiError> {
    let ctx = &ctx.with_action("retrieve");
    let mode = resource::authorize::<P>(ctx, "retrieve").map_err(|_| ApiError::NotFound)?;
    let id = key_in_url::<P::Model>(key).ok_or(ApiError::NotFound)?;
    let pk = Prefix::root::<P::Model>().col::<KeyOf<P::Model>>(P::Model::PK);
    let mut query = P::query(ctx, mode).filter(pk.eq(id));
    if let Some(link) = link {
        query = link(query, outer.ok_or(ApiError::NotFound)?).ok_or(ApiError::NotFound)?;
    }
    match ctx.db.count(&query).await? {
        0 => Err(ApiError::NotFound),
        _ => Ok(()),
    }
}

/// The parents of a resource nested under `P`'s own routes
/// (`under = TrainResource`): `P` alone.
pub fn root<P: Resource>() -> Vec<Level> {
    vec![Level::of::<P>(None)]
}
