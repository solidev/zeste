//! What is embedded of an article.

use zeste::embed::EmbedText;
use zeste::prelude::*;
use zeste::query::Value;

use super::{Article, ArticleId};

/// An article's name and text.
#[derive(Debug, Row)]
#[row(of = Article)]
pub struct ArticleText {
    pub id: ArticleId,
    pub name: String,
    pub content_src: String,
}

impl EmbedText for ArticleText {
    type Model = Article;
    fn key(&self) -> Value {
        self.id.into_raw().into()
    }
    fn text(&self) -> String {
        format!("{}\n{}", self.name, self.content_src)
    }
}
