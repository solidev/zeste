//! `GET /<path>/{id}/similar`: the rows closest to an object by a vector
//! column, what `#[resource(.., similar(embedding, cosine, max_rows =
//! 20))]` adds (zeste's feature `vector`).
//!
//! Never a raw search of the table: the object is read as a retrieve
//! reads it, in the user's mode (unseen: 404, so a hidden row's vector
//! cannot be probed); the candidates are the rows the list shows this
//! user, its filters and search applied (`?department=78`), the object
//! itself left out. The index's scan is iterative, so that a filter that
//! keeps few rows still fills the answer.
//!
//! Each row is answered as the list answers it, with its `distance` to
//! the object; `?max_distance=` keeps the closer ones.

use serde_json::{Value, json};
use zeste_query::vector::{Distance, Iterative, VectorFeature, VectorScan, VectorType};
use zeste_query::{KeyOf, Model, Nullity, Path, Prefix, Single, ToValue};

use super::read::{field_set, filtered, serialize};
use super::{Action, ActionFn, ActionInput, Method, Resource, Serializer};
use crate::auth::Ctx;
use crate::error::ApiError;
use crate::openapi::{Components, Parameter};
use crate::params::Parser;

/// A model's vector field, an `Option` or not: what `similar` reads of
/// the object and of each row.
pub trait Held<V> {
    /// The vector, when the row has one.
    fn held(&self) -> Option<&V>;
}

impl<V: VectorType> Held<V> for V {
    fn held(&self) -> Option<&V> {
        Some(self)
    }
}

impl<V: VectorType> Held<V> for Option<V> {
    fn held(&self) -> Option<&V> {
        self.as_ref()
    }
}

/// What a resource's `similar(..)` says: the column, how to read it from
/// a row, the distance, the most rows answered.
pub struct Similar<R: Resource, V, N> {
    /// The vector column.
    pub column: Path<V, N>,
    /// Its value in a row.
    pub value: for<'r> fn(&'r R::Model) -> Option<&'r V>,
    /// The distance the rows are ordered by.
    pub distance: Distance,
    /// The most rows answered.
    pub max_rows: u64,
}

/// Runs `similar` for the object of `input`.
pub async fn run<R, V, N>(
    ctx: &Ctx,
    input: ActionInput<R>,
    similar: Similar<R, V, N>,
) -> Result<Value, ApiError>
where
    R: Resource,
    V: VectorType + ToValue + Clone + Send + Sync,
    N: Nullity + Single + VectorFeature,
{
    let mut parser = Parser::new(&input.params);
    let max_distance: Option<f64> = parser.number(&["max_distance"]);
    parser.finish()?;
    let object = input.object.ok_or(ApiError::NotFound)?;
    let Some(target) = (similar.value)(&object).cloned() else {
        // An object without a vector has no neighbours.
        return Ok(Value::Array(Vec::new()));
    };
    let exclude = input.id.map(|id| {
        let pk = Prefix::root::<R::Model>().col::<KeyOf<R::Model>>(R::Model::PK);
        pk.ne(id)
    });
    closest::<R, V, N>(
        ctx,
        input.mode,
        &input.params,
        &similar,
        target,
        exclude,
        max_distance,
    )
    .await
}

/// The rows the list shows in `mode`, closest to `target` first, each as
/// the list sends it with its `distance`: what `similar` and `semantic`
/// answer.
pub(super) async fn closest<R, V, N>(
    ctx: &Ctx,
    mode: R::Mode,
    params: &crate::params::QueryParams,
    similar: &Similar<R, V, N>,
    target: V,
    exclude: Option<zeste_query::Cond>,
    max_distance: Option<f64>,
) -> Result<Value, ApiError>
where
    R: Resource,
    V: VectorType + ToValue + Clone + Send + Sync,
    N: Nullity + Single + VectorFeature,
{
    let distance = || {
        similar
            .distance
            .expr(similar.column.clone(), target.clone())
    };
    // A row without a vector is no one's neighbour.
    let mut query = filtered::<R>(ctx, mode, params)?.filter(similar.column.clone().is_not_null());
    if let Some(exclude) = exclude {
        query = query.filter(exclude);
    }
    if let Some(max) = max_distance {
        query = query.filter(distance().le(max));
    }
    let query = query
        .order_by([distance().asc()])
        .limit(similar.max_rows)
        .vector_scan(VectorScan::hnsw().iterative(Iterative::Strict))
        .vector_scan(VectorScan::ivfflat().iterative());
    let rows = ctx.db.all(&query).await?;
    let distances: Vec<Option<f64>> = rows
        .iter()
        .map(|row| {
            let value = (similar.value)(row)?;
            Some(similar.distance.between(target.values(), value.values()))
        })
        .collect();
    let fields = field_set::<R>(ctx, mode, params)?;
    let outs = serialize::<R::Out>(ctx, rows, &fields).await?;
    let mut answer = Vec::with_capacity(outs.len());
    for (out, distance) in outs.into_iter().zip(distances) {
        let mut value = serde_json::to_value(out).map_err(|e| ApiError::Internal(e.to_string()))?;
        if let Value::Object(fields) = &mut value {
            fields.insert("distance".to_owned(), json!(distance));
        }
        answer.push(value);
    }
    Ok(Value::Array(answer))
}

/// The action `similar` of `R`, run by `run` (the derive's function that
/// calls [`run`] with the resource's column).
pub fn action<R: Resource>(run: ActionFn<R>) -> Action<R> {
    Action {
        name: "similar",
        detail: true,
        method: Method::Get,
        path: "similar",
        run,
        parameters: || {
            let schema = json!({ "type": "number", "minimum": 0 });
            vec![
                Parameter::new("max_distance", schema)
                    .described("Only the rows at most this distance away."),
            ]
        },
        segments: |_| Ok(()),
        path_parameters: Vec::new,
        body: None,
        description: "The rows closest to this one.\n\nThe rows the list shows, \
                      filtered as it is, ordered by their distance to this one, each with \
                      its `distance`; this one left out.",
        cached: false,
        reads: &[],
        status: 200,
        throttle: None,
        touches: None,
        transfer: Default::default(),
        answers: &[],
        answer: answer::<R>,
    }
}

/// `[ {..the output.., "distance": 0.12} ]`.
pub(super) fn answer<R: Resource>(components: &mut Components) -> Value {
    let out = <R::Out as Serializer>::schema(components);
    let distance = json!({
        "type": "object",
        "required": ["distance"],
        "properties": { "distance": {
            "type": ["number", "null"],
            "description": "Its distance to the object asked about."
        } }
    });
    json!({ "type": "array", "items": { "allOf": [out, distance] } })
}
