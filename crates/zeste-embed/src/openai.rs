//! [`OpenAi`]: a server speaking OpenAI's `POST /v1/embeddings`: OpenAI
//! itself, Mistral, Scaleway, and the local ones (Hugging Face's TEI,
//! Ollama, vLLM, LiteLLM). Feature `embed-openai`.

use serde::Deserialize;
use serde_json::json;

use zeste::api::BoxFuture;

use super::{EmbedError, Embedder};

/// An OpenAI-compatible embeddings server.
#[derive(Debug, Clone)]
pub struct OpenAi {
    client: reqwest::Client,
    /// `https://api.openai.com/v1`: `/embeddings` is added.
    base: String,
    model: String,
    dimensions: usize,
    key: Option<String>,
}

impl OpenAi {
    /// The server at `base` (its `/v1`), its `model`, of vectors of
    /// `dimensions`; `key` sent as a bearer token.
    pub fn new(base: &str, model: &str, dimensions: usize, key: Option<String>) -> OpenAi {
        OpenAi {
            client: reqwest::Client::new(),
            base: base.trim_end_matches('/').to_owned(),
            model: model.to_owned(),
            dimensions,
            key,
        }
    }

    async fn post(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, EmbedError> {
        let mut request = self
            .client
            .post(format!("{}/embeddings", self.base))
            .json(&json!({ "model": self.model, "input": texts }));
        if let Some(key) = &self.key {
            request = request.bearer_auth(key);
        }
        let unavailable = |e: reqwest::Error| EmbedError::Unavailable(e.to_string());
        let answer = request.send().await.map_err(unavailable)?;
        let status = answer.status();
        if !status.is_success() {
            let body = answer.text().await.unwrap_or_default();
            return Err(EmbedError::Unavailable(format!("{status}: {body}")));
        }
        let mut answer: Answer = answer
            .json()
            .await
            .map_err(|e| EmbedError::Answer(e.to_string()))?;
        answer.data.sort_by_key(|d| d.index);
        Ok(answer.data.into_iter().map(|d| d.embedding).collect())
    }
}

/// `{"data": [{"embedding": [..], "index": 0}, ..]}`.
#[derive(Deserialize)]
struct Answer {
    data: Vec<Datum>,
}

#[derive(Deserialize)]
struct Datum {
    embedding: Vec<f32>,
    #[serde(default)]
    index: usize,
}

impl Embedder for OpenAi {
    fn model(&self) -> &str {
        &self.model
    }

    fn dimensions(&self) -> usize {
        self.dimensions
    }

    fn embed<'a>(
        &'a self,
        texts: &'a [String],
    ) -> BoxFuture<'a, Result<Vec<Vec<f32>>, EmbedError>> {
        Box::pin(self.post(texts))
    }
}
