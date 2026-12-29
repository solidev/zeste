//! The railway's library: articles searched by their words, and who may
//! read which.

use zeste::db::types::TsVector;
use zeste::prelude::*;
use zeste_auth::models::{Group, GroupId, User, UserId};

// ANCHOR: sql-function
zeste::sql_function!(
    /// The text without accents, in capitals, its blanks single.
    pub normalize_text(Option<String>) -> String
);
// ANCHOR_END: sql-function

/// An article.
#[derive(Debug, Clone, Model)]
#[model(table = "library_article")]
#[index(gin(search))]
pub struct Article {
    pub id: ArticleId,
    #[column(max_length = 200)]
    pub name: String,
    pub body: String,
    /// Its words, in French: written by the database.
    #[column(
        sql = "tsvector",
        generated = "to_tsvector('french', name || ' ' || body)"
    )]
    pub search: TsVector,
}

// ANCHOR: levels
/// What a user may do with an article: `Edit` brings `Review` and
/// `Translate`, side by side, and each of them `Read`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Levels)]
#[levels(implies(Edit => [Review, Translate], Review => [Read], Translate => [Read]))]
pub enum Access {
    Edit,
    Review,
    Translate,
    Read,
}
// ANCHOR_END: levels

/// Who holds which level on which article: a user, or a group.
#[derive(Debug, Clone, Model)]
#[model(table = "library_article_grant", grants(target = Article, levels = Access))]
pub struct ArticleGrant {
    pub id: ArticleGrantId,
    #[fk(Article, on_delete = cascade)]
    pub target_id: ArticleId,
    #[fk(User, on_delete = cascade)]
    pub user_id: Option<UserId>,
    #[fk(Group, on_delete = cascade)]
    pub group_id: Option<GroupId>,
    #[column(max_length = 10)]
    pub permission: Access,
}
