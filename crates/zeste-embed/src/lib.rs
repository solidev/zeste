//! Embeddings (feature `embed`; an OpenAI-compatible server with
//! `embed-openai`): texts made into vectors by an embedding model, the
//! service that does it, and what fills a model's vector columns.
//!
//! ```ignore
//! # // from: examples/services/src/lib.rs#embed
//! fn embeddings() -> Embeddings {
//!     Embeddings::from_env().unwrap_or_else(|_| Embeddings::new(Fake::new(8)))
//! }
//! ```
//!
//! | | |
//! | --- | --- |
//! | `ZESTE_EMBED_URL` | `openai://api.openai.com/v1?model=text-embedding-3-small&dimensions=1536`, `openai+http://localhost:8080/v1?model=bge-m3&dimensions=1024` (TEI, Ollama, vLLM…), `fake:?dimensions=8` (a vector from the text's hash, for tests); `batch=32` |
//! | `ZESTE_EMBED_KEY` | the server's key, sent as `Authorization: Bearer …` |
//!
//! An [`Embedder`] makes the vectors: [`Fake`], [`openai::OpenAi`], or
//! one of the application's own (a local model). [`Embeddings`] is the
//! plugin and the service (`ctx.service::<Embeddings>()`), its texts sent
//! in batches.
//!
//! The model and its dimension are settings: the vectors of two models
//! are not comparable, so each vector is stored beside the name of the
//! model that made it, and a change of model is a new filling.

// What the derives write, `::zeste::…`, is zeste's core: this crate is a
// plugin outside it (the book, "Plugins").
extern crate zeste_core as zeste;

mod embedder;
mod fake;
mod fill;
#[cfg(feature = "openai")]
pub mod openai;
mod plugin;
#[cfg(test)]
mod tests;

pub use embedder::{EmbedError, Embedder};
pub use fake::Fake;
pub use fill::{
    EmbedText, Embedded, EmbeddingStore, FillError, Filled, Filler, Target, VectorColumn, fill,
};
#[cfg(feature = "jobs")]
pub use plugin::FillVectors;

use std::sync::Arc;

use zeste::db::types::Vector;

/// The embeddings plugin, and the service that embeds: see the
/// [module](self).
#[derive(Clone)]
pub struct Embeddings {
    embedder: Arc<dyn Embedder>,
    batch: usize,
    /// The models whose vectors it fills (`.model::<M>()`).
    fillers: Arc<Vec<Filler>>,
}

impl Embeddings {
    /// With `embedder`, 32 texts a request.
    pub fn new(embedder: impl Embedder) -> Embeddings {
        Embeddings {
            embedder: Arc::new(embedder),
            batch: 32,
            fillers: Arc::default(),
        }
    }

    /// From `ZESTE_EMBED_URL` and `ZESTE_EMBED_KEY`: see the
    /// [module](self). Unset, an error: a vector made by no model is not
    /// a default.
    pub fn from_env() -> Result<Embeddings, String> {
        let var = zeste::db::settings::text;
        let url = var("ZESTE_EMBED_URL").ok_or("ZESTE_EMBED_URL is not set (see zeste::embed)")?;
        let (embedder, batch) = embedder::from_url(&url, var("ZESTE_EMBED_KEY"))?;
        Ok(Embeddings {
            embedder,
            batch: batch.unwrap_or(32),
            fillers: Arc::default(),
        })
    }

    /// At most `n` texts a request.
    pub fn batch(mut self, n: usize) -> Embeddings {
        self.batch = n.max(1);
        self
    }

    /// The vectors of `M`'s `#[embed(..)]`s are filled by the command
    /// `embed` and the job `zeste.embed`.
    pub fn filling<M: Embedded>(mut self) -> Embeddings {
        Arc::make_mut(&mut self.fillers).extend(M::fillers());
        self
    }

    /// The names of the vectors it fills (`catalog_article.embedding`).
    pub fn fills(&self) -> Vec<&str> {
        self.fillers.iter().map(|f| f.name.as_str()).collect()
    }

    /// Fills the vectors named `only` (all of them when empty): those
    /// missing, made from another text or by another model; every one
    /// with `force`.
    pub async fn fill_all(
        &self,
        db: &zeste::db::Db,
        only: &[String],
        force: bool,
    ) -> Result<Vec<(String, Filled)>, FillError> {
        let mut out = Vec::new();
        for filler in self.fillers.iter() {
            if only.is_empty() || only.contains(&filler.name) {
                out.push((filler.name.clone(), (filler.run)(db, self, force).await?));
            }
        }
        Ok(out)
    }

    /// The model's name, stored beside each vector.
    pub fn model(&self) -> &str {
        self.embedder.model()
    }

    /// The length of its vectors.
    pub fn dimensions(&self) -> usize {
        self.embedder.dimensions()
    }

    /// The vectors of `texts`, in their order, in batches.
    pub async fn embed(&self, texts: &[String]) -> Result<Vec<Vector>, EmbedError> {
        let mut out = Vec::with_capacity(texts.len());
        for batch in texts.chunks(self.batch) {
            let vectors = self.embedder.embed(batch).await?;
            if vectors.len() != batch.len() {
                return Err(EmbedError::Answer(format!(
                    "{} vectors for {} texts",
                    vectors.len(),
                    batch.len()
                )));
            }
            for vector in vectors {
                if vector.len() != self.dimensions() {
                    return Err(EmbedError::Answer(format!(
                        "a vector of {} dimensions, {} expected (ZESTE_EMBED_URL's dimensions)",
                        vector.len(),
                        self.dimensions()
                    )));
                }
                out.push(Vector(vector));
            }
        }
        Ok(out)
    }

    /// The vector of one text: a search's.
    pub async fn embed_one(&self, text: &str) -> Result<Vector, EmbedError> {
        let mut vectors = self.embed(&[text.to_owned()]).await?;
        vectors
            .pop()
            .ok_or_else(|| EmbedError::Answer("no vector".into()))
    }
}
