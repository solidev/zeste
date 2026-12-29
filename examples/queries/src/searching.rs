//! Searches: a function of the database, words, meanings.

use zeste::api::Identity;
use zeste::db::Error;
use zeste::db::types::Vector;
use zeste::prelude::*;
use zeste::query::text_search::TsQuery;
use zeste::query::vector::{Iterative, VectorScan};

use crate::models::{Access, Article, Chunk, normalize_text};

/// The article of that name, however it is spelt.
pub async fn named(db: &Db, name: &str) -> Result<Option<Article>, Error> {
    let key = name.to_uppercase();
    // ANCHOR: sql-function
    let query = Query::<Article>::new().filter(normalize_text(Article::name()).eq(key));
    // ANCHOR_END: sql-function
    db.first(&query).await
}

/// What a search box finds: `train de nuit -bus`, the best first.
pub async fn words(db: &Db, text: &str) -> Result<Vec<Article>, Error> {
    // ANCHOR: text-search
    let q = TsQuery::websearch(text).config("french");
    let query = Query::<Article>::new()
        .filter(Article::search().matches(q.clone()))
        .order_by([Article::search().rank_cd(q).desc()]);
    // ANCHOR_END: text-search
    db.all(&query).await
}

/// The pieces nearest to a meaning, of the articles the user may read.
pub async fn nearest(db: &Db, user: &Identity, near: Vector) -> Result<Vec<Chunk>, Error> {
    // ANCHOR: vector-scan
    let readable = Query::<Article>::new().filter(Article::granted(user, Access::Read));
    let query = Query::<Chunk>::new()
        .filter(Chunk::article_id().in_sub(readable.select(Article::id())))
        .order_by([Chunk::embedding().cosine_distance(&near).asc()])
        .limit(20)
        .vector_scan(
            VectorScan::hnsw()
                .ef_search(100)
                .iterative(Iterative::Relaxed),
        );
    // ANCHOR_END: vector-scan
    db.all(&query).await
}
