//! The articles cut in pieces, each with what it means: a vector.

use zeste::db::types::Vector;
use zeste::prelude::*;

use super::{Article, ArticleId};

/// A piece of an article and its embedding (of three dimensions here, for
/// the example: a model's has hundreds).
#[derive(Debug, Clone, Model)]
#[model(table = "library_chunk")]
#[index(hnsw(embedding, cosine))]
pub struct Chunk {
    pub id: ChunkId,
    #[fk(Article, on_delete = cascade)]
    pub article_id: ArticleId,
    pub text: String,
    #[column(sql = "vector(3)")]
    pub embedding: Vector,
}
