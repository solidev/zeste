//! `GET /<path>/semantic?q=…`: the rows whose vector is closest to a
//! text's, what `#[resource(.., semantic(embedding, cosine))]` adds (zeste's
//! features `vector`, and `embed` for the embedder).
//!
//! The text is made into a vector by the application's embedder (the
//! [`QueryEmbedder`] service, which `zeste::embed::Embeddings` installs);
//! the rows are those the list shows this user, its filters and search
//! applied, as `similar`'s are, closest first, each with its `distance`.

use std::sync::Arc;

use serde_json::{Value, json};
use zeste_query::vector::{VectorFeature, VectorType};
use zeste_query::{Nullity, Single, ToValue};

use super::similar::{Similar, answer, closest};
use super::{Action, ActionFn, ActionInput, Method, Resource};
use crate::auth::{BoxFuture, Ctx};
use crate::error::ApiError;
use crate::openapi::Parameter;
use crate::params::Parser;

/// A searched text to its vector, or why it has none.
pub type EmbedQuery = dyn Fn(String) -> BoxFuture<'static, Result<Vec<f32>, String>> + Send + Sync;

/// What makes a vector of a searched text.
#[derive(Clone)]
pub struct QueryEmbedder(pub Arc<EmbedQuery>);

/// Runs `semantic`.
pub async fn run<R, V, N>(
    ctx: &Ctx,
    input: ActionInput<R>,
    semantic: Similar<R, V, N>,
) -> Result<Value, ApiError>
where
    R: Resource,
    V: VectorType + ToValue + Clone + Send + Sync,
    N: Nullity + Single + VectorFeature,
{
    let mut parser = Parser::new(&input.params);
    let text: Option<String> = parser.required("q");
    let max_distance: Option<f64> = parser.number(&["max_distance"]);
    parser.finish()?;
    let text = text.ok_or(ApiError::NotFound)?;
    let embedder = ctx.service::<QueryEmbedder>().ok_or_else(|| {
        ApiError::Internal(
            "`semantic` needs an embedder: .with(zeste::embed::Embeddings::from_env()?)".into(),
        )
    })?;
    let vector = (embedder.0)(text).await.map_err(ApiError::Internal)?;
    let target = V::from_values(vector);
    closest::<R, V, N>(
        ctx,
        input.mode,
        &input.params,
        &semantic,
        target,
        None,
        max_distance,
    )
    .await
}

/// The action `semantic` of `R`.
pub fn action<R: Resource>(run: ActionFn<R>) -> Action<R> {
    Action {
        name: "semantic",
        detail: false,
        method: Method::Get,
        path: "semantic",
        run,
        parameters: || {
            vec![
                Parameter::new("q", json!({ "type": "string" }))
                    .required(true)
                    .described("The text searched: its meaning, not its words."),
                Parameter::new("max_distance", json!({ "type": "number", "minimum": 0 }))
                    .described("Only the rows at most this distance away."),
            ]
        },
        segments: |_| Ok(()),
        path_parameters: Vec::new,
        body: None,
        description: "The rows closest in meaning to a text.\n\nThe rows the list shows, \
                      filtered as it is, ordered by the distance of their vector to the \
                      text's, each with its `distance`.",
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
