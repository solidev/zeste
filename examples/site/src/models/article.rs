//! The library's news, in the site's languages.

use std::collections::BTreeMap;

use jiff::Timestamp;
use zeste::prelude::*;
use zeste::table::Table;

use crate::Lang;

// ANCHOR: i18n
/// An article: its title, its address and its text in each language.
#[zeste::i18n]
#[derive(Debug, Clone, Model)]
#[model(table = "library_article")]
pub struct Article {
    pub id: ArticleId,
    #[i18n]
    #[column(max_length = 200)]
    pub title: String, // title_fr: String, title_en: Option<String>, …
    #[i18n]
    #[column(max_length = 200, unique)]
    pub slug: String,
    #[i18n]
    pub body: String,
    #[column(db_default = "now()")]
    pub published: Timestamp,
    /// The tables of its text, by number: one grid for every language.
    #[column(default = Json::default(), db_default = "'{}'::jsonb")]
    pub tables: Json<BTreeMap<String, Table<Lang>>>,
}
// ANCHOR_END: i18n
