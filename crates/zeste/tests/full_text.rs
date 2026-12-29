//! Full-text search on a stored `tsvector`: a generated column in a
//! configuration, a GIN index serving `@@`, a rank, a headline, and the
//! search modes `stored` and `full_text` with a configuration.
//!
//! Runs when `ZESTE_TEST_DATABASE_URL` is set.

use zeste::db::types::TsVector;
use zeste::prelude::*;
use zeste::query::text_search::TsQuery;

#[derive(Debug, Clone, Model)]
#[model(table = "fts_article")]
#[index(gin(search))]
pub struct Article {
    pub id: i64,
    pub label: String,
    /// The label's words, in French: made by the database.
    #[column(sql = "tsvector", generated = "to_tsvector('french', label)")]
    pub search: TsVector,
}

async fn schema(name: &str) -> Option<Db> {
    let url = zeste::db::testing::database_url()?;
    let db = Db::connect_fresh_schema(&url, name)
        .await
        .expect("a schema");
    db.batch_execute(&zeste::schema::ddl(
        &[zeste::schema::Table::of::<Article>()],
    ))
    .await
    .unwrap();
    db.batch_execute(
        "INSERT INTO fts_article (id, label) VALUES
         (1, 'La gare de Lyon et ses trains de nuit'),
         (2, 'Les gares du Nord'),
         (3, 'Un train de nuit pour Rome, un train de jour pour Milan'),
         (4, 'Le bus de nuit')",
    )
    .await
    .unwrap();
    Some(db)
}

async fn ids(db: &Db, q: Query<Article>) -> Vec<i64> {
    db.all(&q)
        .await
        .unwrap()
        .into_iter()
        .map(|a| a.id)
        .collect()
}

fn by_id(cond: Cond) -> Query<Article> {
    Query::<Article>::new()
        .filter(cond)
        .order_by([Article::id().asc()])
}

#[tokio::test]
async fn queries_ranks_and_headlines() {
    let Some(db) = schema("zeste_fts_queries").await else {
        return;
    };
    let fr = |q: TsQuery| q.config("french");
    // "gares" finds "gare" (French stems); a search box's syntax.
    let gares = fr(TsQuery::websearch("gares"));
    assert_eq!(
        ids(&db, by_id(Article::search().matches(gares))).await,
        [1, 2]
    );
    let not_bus = fr(TsQuery::websearch("nuit -bus"));
    assert_eq!(
        ids(&db, by_id(Article::search().matches(not_bus))).await,
        [1, 3]
    );
    let phrase = fr(TsQuery::phrase("train de nuit"));
    assert_eq!(
        ids(&db, by_id(Article::search().matches(phrase))).await,
        [1, 3]
    );
    let raw = fr(TsQuery::raw("gare & !nord"));
    assert_eq!(ids(&db, by_id(Article::search().matches(raw))).await, [1]);
    // The best first: "train" twice in the third.
    let train = fr(TsQuery::plain("train"));
    let ranked = Query::<Article>::new()
        .filter(Article::search().matches(train.clone()))
        .order_by([
            Article::search().rank_cd(train.clone()).desc(),
            Article::id().asc(),
        ]);
    assert_eq!(ids(&db, ranked).await, [3, 1]);
    // The label, its words marked.
    let headline = Query::<Article>::new()
        .filter(Article::id().eq(4))
        .select(Article::label().headline(fr(TsQuery::plain("bus"))));
    let rows: Vec<(String,)> = db.rows(&headline).await.unwrap();
    assert_eq!(rows[0].0, "Le <b>bus</b> de nuit");
}

#[tokio::test]
async fn a_gin_index_serves_the_match() {
    let Some(db) = schema("zeste_fts_index").await else {
        return;
    };
    let q = Query::<Article>::new()
        .filter(Article::search().matches(TsQuery::websearch("gare").config("french")));
    let sql = q.to_sql().unwrap();
    let tx = db.begin().await.unwrap();
    tx.db()
        .batch_execute("SET LOCAL enable_seqscan = off")
        .await
        .unwrap();
    let plan: Vec<(String,)> = tx
        .db()
        .query_sql(&format!("EXPLAIN {}", sql.text), &sql.params)
        .await
        .unwrap();
    let plan: Vec<String> = plan.into_iter().map(|(line,)| line).collect();
    assert!(
        plan.iter().any(|l| l.contains("fts_article_search_idx")),
        "{plan:#?}"
    );
}

#[zeste::serializer(model = Article, fields(id, label))]
pub struct ArticleOut {}

/// Searched by the stored vector, and by the label's own made on the fly.
#[derive(zeste::Resource)]
#[resource(model = Article, path = "articles", out = ArticleOut)]
#[rule(anyone)]
#[search(Article::search(), stored("french"))]
#[ordering(by(id), default("id"))]
pub struct ArticleResource;

/// The label alone, its vector made on the fly in French.
#[derive(zeste::Resource)]
#[resource(model = Article, path = "labels", out = ArticleOut)]
#[rule(anyone)]
#[search(Article::label(), full_text("french"))]
#[ordering(by(id), default("id"))]
pub struct LabelResource;

#[tokio::test]
async fn the_search_modes_with_a_configuration() {
    let Some(db) = schema("zeste_fts_modes").await else {
        return;
    };
    let app = zeste::Application::new("Fts", "1").api(
        zeste::api::Api::new("fts")
            .resource::<ArticleResource>()
            .resource::<LabelResource>(),
    );
    let client = zeste::testing::Client::new(&app, &db);
    let ids = async |url: &str| -> Vec<i64> {
        let answer = client.get(url).send().await;
        assert_eq!(answer.status(), 200, "{}", answer.text());
        let body = answer.json();
        let rows = body.get("results").cloned().unwrap_or(body);
        rows.as_array()
            .unwrap()
            .iter()
            .map(|r| r["id"].as_i64().unwrap())
            .collect()
    };
    assert_eq!(ids("/articles?search=gares").await, [1, 2]);
    assert_eq!(ids("/articles?search=nuit%20trains").await, [1, 3]);
    assert_eq!(ids("/labels?search=gares").await, [1, 2]);
}
