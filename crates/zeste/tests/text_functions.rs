//! Texts on PostgreSQL: Django's case-sensitive lookups against `LIKE`'s
//! case, texts aggregated, trigram similarity; bytes and a geometry
//! widened.
//!
//! Runs when `ZESTE_TEST_DATABASE_URL` is set.

use zeste::prelude::*;
use zeste::query::func;

#[derive(Debug, Clone, Model)]
#[model(table = "txt_shelf")]
pub struct Shelf {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Model)]
#[model(table = "txt_article")]
pub struct Article {
    pub id: i64,
    pub label: String,
    #[fk(Shelf)]
    pub shelf_id: i64,
}

async fn schema(name: &str) -> Option<Db> {
    let url = zeste::db::testing::database_url()?;
    let db = Db::connect_fresh_schema(&url, name)
        .await
        .expect("a schema");
    // In `public`, which every test's `search_path` keeps; one test at a
    // time.
    db.batch_execute(
        "SELECT pg_advisory_xact_lock(7226392130127071);
         CREATE EXTENSION IF NOT EXISTS pg_trgm WITH SCHEMA public;",
    )
    .await
    .unwrap();
    db.batch_execute(&zeste::schema::ddl(&[
        zeste::schema::Table::of::<Shelf>(),
        zeste::schema::Table::of::<Article>(),
    ]))
    .await
    .unwrap();
    db.batch_execute(
        "INSERT INTO txt_shelf (id, name) VALUES (1, 'Fruits'), (2, 'Empty');
         INSERT INTO txt_article (id, label, shelf_id) VALUES
         (1, 'Pomme Golden', 1), (2, 'pomme gala', 1), (3, 'Poire 50%_off', 1), (4, 'GOLDEN', 1)",
    )
    .await
    .unwrap();
    Some(db)
}

/// The keys of the articles `cond` keeps.
async fn ids(db: &Db, cond: Cond) -> Vec<i64> {
    let q = Query::<Article>::new()
        .filter(cond)
        .order_by([Article::id().asc()]);
    db.all(&q)
        .await
        .unwrap()
        .into_iter()
        .map(|a| a.id)
        .collect()
}

#[tokio::test]
async fn the_case_sensitive_lookups() {
    let Some(db) = schema("zeste_text_lookups").await else {
        return;
    };
    let label = Article::label;
    assert_eq!(ids(&db, label().contains("olden")).await, [1]);
    assert_eq!(ids(&db, label().icontains("olden")).await, [1, 4]);
    assert_eq!(ids(&db, label().startswith("Pomme")).await, [1]);
    assert_eq!(ids(&db, label().endswith("Golden")).await, [1]);
    assert_eq!(ids(&db, label().iendswith("golden")).await, [1, 4]);
    // The wildcards in a term are plain.
    assert_eq!(ids(&db, label().contains("%_")).await, [3]);
    assert_eq!(ids(&db, label().contains("_")).await, [3]);
}

/// The labels of a shelf's articles, joined and gathered, by a sub-query
/// of each shelf: sorted, null without articles.
#[tokio::test]
async fn texts_aggregated_by_a_sub_query() {
    let Some(db) = schema("zeste_text_aggregates").await else {
        return;
    };
    // The capitalised ones: their order is the same in every collation.
    let articles = || {
        Query::<Article>::new()
            .filter(Article::shelf_id().eq(Shelf::id().outer()))
            .filter(Article::label().startswith("P"))
    };
    let q = Query::<Shelf>::new()
        .select((
            articles().scalar(func::string_agg(Article::label(), "|")),
            articles().scalar(Article::label().lower().array_agg()),
        ))
        .order_by([Shelf::id().asc()]);
    let rows: Vec<(Option<String>, Option<Vec<String>>)> = db.rows(&q).await.unwrap();
    assert_eq!(rows[0].0.as_deref(), Some("Poire 50%_off|Pomme Golden"));
    assert_eq!(
        rows[0].1.as_deref().unwrap(),
        ["poire 50%_off", "pomme golden"]
    );
    assert_eq!(rows[1], (None, None));
}

/// The articles closest to a misspelt label, by trigram similarity; a
/// short term against a part of a label.
#[cfg(feature = "trigram")]
#[tokio::test]
async fn trigram_similarity() {
    let Some(db) = schema("zeste_text_trigram").await else {
        return;
    };
    let close = Article::label().lower().similarity("pome golde");
    let q = Query::<Article>::new()
        .filter(close.clone().gt(0.3))
        .order_by([close.desc(), Article::id().asc()])
        .select(Article::id());
    let ids: Vec<(i64,)> = db.rows(&q).await.unwrap();
    assert_eq!(ids, [(1,), (4,)]);
    let part = Article::label().word_similarity("gala");
    let q = Query::<Article>::new()
        .filter(part.gt(0.9))
        .select(Article::id());
    let ids: Vec<(i64,)> = db.rows(&q).await.unwrap();
    assert_eq!(ids, [(2,)]);
}

/// `zeste check` wants a domain declaring `pg_trgm` once the feature is
/// on.
#[cfg(feature = "trigram")]
#[test]
fn check_wants_pg_trgm_declared() {
    let tables = || vec![zeste::schema::Table::of::<Article>()];
    let domain = || zeste::db::migrations::Domain::new("txt", "/nowhere", tables());
    let without = zeste::api::Application::new("Check", "1").models(domain());
    // Only what this feature asks (another feature may ask its own).
    let trgm = |app: &zeste::api::Application| -> Vec<String> {
        let all = app.missing_extensions().into_iter();
        all.filter(|line| line.contains("pg_trgm")).collect()
    };
    assert_eq!(
        trgm(&without),
        [
            "zeste's feature `trigram` uses the extension `pg_trgm`, which no domain declares: \
             add `.extension(\"pg_trgm\")` to a domain"
        ]
    );
    let with = zeste::api::Application::new("Check", "1").models(domain().extension("pg_trgm"));
    assert!(trgm(&with).is_empty());
}
