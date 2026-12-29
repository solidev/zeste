//! The table of the articles.

use zeste::db::types::Vector;
use zeste::prelude::*;

use super::embedding::ArticleText;

// ANCHOR: model
/// An article: when it was created and changed, its flags, its text in
/// markdown and in HTML are the behaviours' columns.
#[zeste::with_fields(
    zeste::behaviours::tracking,
    zeste::behaviours::flags,
    zeste::behaviours::content
)]
#[derive(Debug, Clone, Model)]
#[model(table = "lab_article")]
#[index(hnsw(embedding, cosine))]
#[embed(text = ArticleText, into = embedding, model = embedding_model, stored_text = embedded_text)]
pub struct Article {
    pub id: ArticleId,
    #[column(max_length = 200)]
    pub name: String,
    /// What it says, as a vector; by which model, from which text.
    #[column(sql = "vector(8)")]
    pub embedding: Option<Vector>,
    pub embedding_model: Option<String>,
    pub embedded_text: Option<String>,
}
// ANCHOR_END: model
