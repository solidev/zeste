//! The lab's articles, `/articles`: the behaviours zeste gives, and the
//! articles nearest to another by what they say.

mod embedding;
mod model;
mod views;

pub use model::{Article, ArticleColumn, ArticleId};
pub use views::{ArticleFlags, ArticleIn, ArticleOut, ArticleResource};

use zeste::schema::Table;

/// The table of the articles.
pub fn schema() -> Vec<Table> {
    vec![Table::of::<Article>()]
}
