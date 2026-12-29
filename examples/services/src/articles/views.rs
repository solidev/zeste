//! The articles resource, its behaviours.

use zeste::Resource;
use zeste::behaviours::{Content, Flags, HiddenFlags, Tracking};

use super::Article;

/// An article as it goes out.
#[zeste::serializer(model = Article, fields = all, mandatory(id),
                    exclude(embedding, embedding_model, embedded_text))]
pub struct ArticleOut;

/// What is written of an article.
#[zeste::input(model = Article, fields(name, content_src, flags))]
pub struct ArticleIn;

// ANCHOR: hidden-flags
/// The marks the checks leave, not for the users' lists.
pub struct ArticleFlags;

impl HiddenFlags for ArticleFlags {
    const PREFIXES: &'static [&'static str] = &["check:", "import:"];
}
// ANCHOR_END: hidden-flags

// ANCHOR: resource
/// Everyone reads the articles; the staff writes them.
#[derive(Resource)]
#[resource(model = Article, path = "articles", out = ArticleOut, input = ArticleIn,
           behaviours(Tracking, Flags<ArticleFlags>, Content),
           similar(embedding, cosine, public, max_rows = 10))]
#[rule(staff)]
#[rule(anyone, actions(list, retrieve, get_flags, similar))]
#[ordering(by(id, name), default("name"))]
pub struct ArticleResource;
// ANCHOR_END: resource
