//! Filling the vectors of `#[embed(..)]` with the `Fake` embedder: inline
//! (the row's own column, its model and text kept beside it), and in a
//! side table holding the vectors of two models by kind, classify's form;
//! a second run embeds nothing, a changed text embeds that row again, and
//! a search across the two models finds the close one.
//!
//! Runs when `ZESTE_TEST_DATABASE_URL` is set and the server has pgvector.
#![cfg(feature = "embed")]

use zeste::db::types::Vector;
use zeste::embed::{EmbedText, Embeddings, Fake};
use zeste::prelude::*;
use zeste::query::Value;
use zeste::{Row, TextChoices};

#[derive(Debug, Clone, Model)]
#[model(table = "emb_family")]
pub struct Family {
    pub id: i64,
    pub name: String,
}

/// A catalogue's article: its label alone inline, its label and family
/// in the side table.
#[derive(Debug, Clone, Model)]
#[model(table = "emb_article")]
#[embed(text = ArticleText, into = embedding, model = embedding_model, stored_text = embedded_text)]
#[embed(into = Embedding, by = article_id, kind = Kind::Rich, text = RichText)]
pub struct Article {
    pub id: i64,
    pub label: String,
    #[fk(Family)]
    pub family_id: i64,
    #[column(sql = "vector(32)")]
    pub embedding: Option<Vector>,
    pub embedding_model: Option<String>,
    pub embedded_text: Option<String>,
}

/// An article of a supplier's catalogue.
#[derive(Debug, Clone, Model)]
#[model(table = "emb_external")]
#[embed(into = Embedding, by = external_id, kind = Kind::Libelle, text = ExternalText)]
pub struct External {
    pub id: i64,
    pub libelle: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, TextChoices)]
pub enum Kind {
    #[default]
    #[choice("libelle")]
    Libelle,
    #[choice("rich")]
    Rich,
}

/// The vectors of both, by kind.
#[derive(Debug, Clone, Model)]
#[model(table = "emb_embedding")]
#[embeddings(kind = kind, vector = embedding, model = embedding_model, text = full_libelle)]
pub struct Embedding {
    pub id: i64,
    #[fk(Article)]
    pub article_id: Option<i64>,
    #[fk(External)]
    pub external_id: Option<i64>,
    #[column(max_length = 10)]
    pub kind: Kind,
    pub full_libelle: String,
    #[column(sql = "vector(32)")]
    pub embedding: Option<Vector>,
    pub embedding_model: Option<String>,
}

#[derive(Debug, Row)]
#[row(of = Article)]
pub struct ArticleText {
    pub id: i64,
    pub label: String,
}

impl EmbedText for ArticleText {
    type Model = Article;
    fn key(&self) -> Value {
        self.id.into()
    }
    fn text(&self) -> String {
        self.label.clone()
    }
}

/// The label and the family's name.
#[derive(Debug, Row)]
#[row(of = Article)]
pub struct RichText {
    pub id: i64,
    pub label: String,
    #[row(from = family.name)]
    pub family: String,
}

impl EmbedText for RichText {
    type Model = Article;
    fn key(&self) -> Value {
        self.id.into()
    }
    fn text(&self) -> String {
        format!("{} {}", self.label, self.family)
    }
}

#[derive(Debug, Row)]
#[row(of = External)]
pub struct ExternalText {
    pub id: i64,
    pub libelle: String,
}

impl EmbedText for ExternalText {
    type Model = External;
    fn key(&self) -> Value {
        self.id.into()
    }
    fn text(&self) -> String {
        self.libelle.clone()
    }
}

async fn schema(name: &str) -> Option<Db> {
    let url = zeste::db::testing::database_url()?;
    let db = Db::connect_fresh_schema(&url, name)
        .await
        .expect("a schema");
    let available: Vec<(i64,)> = db
        .query_sql(
            "SELECT count(*) FROM pg_extension WHERE extname = 'vector'",
            &[],
        )
        .await
        .unwrap();
    if available[0].0 == 0 {
        eprintln!("no pgvector in this database: skipped");
        return None;
    }
    let tables = [
        zeste::schema::Table::of::<Family>(),
        zeste::schema::Table::of::<Article>(),
        zeste::schema::Table::of::<External>(),
        zeste::schema::Table::of::<Embedding>(),
    ];
    db.batch_execute(&zeste::schema::ddl(&tables))
        .await
        .unwrap();
    db.batch_execute(
        "INSERT INTO emb_family (id, name) VALUES (1, 'fruits'), (2, 'legumes');
         INSERT INTO emb_article (id, label, family_id) VALUES
         (1, 'pomme golden', 1), (2, 'poire williams', 1), (3, 'carotte nantaise', 2);
         INSERT INTO emb_external (id, libelle) VALUES
         (10, 'POMME GOLDEN cal 75 fruits'), (11, 'carotte sable legumes'), (12, 'kiwi hayward');",
    )
    .await
    .unwrap();
    Some(db)
}

fn embeddings() -> Embeddings {
    Embeddings::new(Fake::new(32))
        .filling::<Article>()
        .filling::<External>()
}

#[tokio::test]
async fn filled_once_then_only_what_changed() {
    let Some(db) = schema("zeste_embed_fill").await else {
        return;
    };
    let embeddings = embeddings();
    assert_eq!(
        embeddings.fills(),
        [
            "emb_article.embedding",
            "emb_embedding.emb_article.rich",
            "emb_embedding.emb_external.libelle"
        ]
    );
    let embedded = async |force: bool| -> Vec<usize> {
        let filled = embeddings.fill_all(&db, &[], force).await.unwrap();
        filled.into_iter().map(|(_, f)| f.embedded).collect()
    };
    assert_eq!(embedded(false).await, [3, 3, 3]);
    // Nothing changed: nothing embedded.
    assert_eq!(embedded(false).await, [0, 0, 0]);
    // A label changed: that article, inline and in the side table.
    db.execute_sql(
        "UPDATE emb_article SET label = 'pomme gala' WHERE id = 1",
        &[],
    )
    .await
    .unwrap();
    assert_eq!(embedded(false).await, [1, 1, 0]);
    // A family renamed: the rich text of its articles.
    db.execute_sql("UPDATE emb_family SET name = 'fruit' WHERE id = 1", &[])
        .await
        .unwrap();
    assert_eq!(embedded(false).await, [0, 2, 0]);
    assert_eq!(embedded(true).await, [3, 3, 3]);
    let article = db
        .first(&Query::<Article>::new().filter(Article::id().eq(1)))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(article.embedding_model.as_deref(), Some("fake"));
    assert_eq!(article.embedded_text.as_deref(), Some("pomme gala"));
    assert_eq!(db.count(&Query::<Embedding>::new()).await.unwrap(), 6);
}

/// The external articles closest to an article's rich vector: one table,
/// two models, one kind each, compared.
#[tokio::test]
async fn an_article_finds_its_external_article() {
    let Some(db) = schema("zeste_embed_search").await else {
        return;
    };
    embeddings().fill_all(&db, &[], false).await.unwrap();
    let rich = Query::<Embedding>::new()
        .filter(Embedding::article_id().eq(1) & Embedding::kind().eq(Kind::Rich));
    let rich = db.first(&rich).await.unwrap().unwrap().embedding.unwrap();
    let closest = Query::<Embedding>::new()
        .filter(Embedding::external_id().is_not_null())
        .order_by([Embedding::embedding().cosine_distance(&rich).asc()])
        .limit(1);
    let closest = db.first(&closest).await.unwrap().unwrap();
    assert_eq!(closest.external_id, Some(10));
}

#[zeste::serializer(model = Article, fields(id, label))]
pub struct ArticleOut {}

/// The articles a user sees: all but the pear; searched by meaning.
#[derive(zeste::Resource)]
#[resource(model = Article, path = "articles", out = ArticleOut,
           query = Query::new().filter(Article::id().ne(2)),
           semantic(embedding, cosine, max_rows = 5))]
#[rule(anyone)]
#[ordering(by(id), default("id"))]
pub struct ArticleResource;

#[cfg(feature = "testing")]
#[tokio::test]
async fn semantic_search_through_the_list() {
    let Some(db) = schema("zeste_embed_semantic").await else {
        return;
    };
    let api = || zeste::api::Api::new("emb").resource::<ArticleResource>();
    // Without an embedder, `zeste check` says so.
    let bare = zeste::Application::new("Emb", "1").api(api());
    assert!(
        bare.missing_extensions()
            .iter()
            .any(|p| p.contains("`semantic` makes a searched text's vector")),
        "{:?}",
        bare.missing_extensions()
    );
    let app = zeste::Application::new("Emb", "1")
        .api(api())
        .with(embeddings());
    embeddings().fill_all(&db, &[], false).await.unwrap();
    let client = zeste::testing::Client::new(&app, &db);
    let answer = client.get("/articles/semantic?q=pomme%20gala").send().await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    let body = answer.json();
    let ids: Vec<i64> = body
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_i64().unwrap())
        .collect();
    // The apple first; the pear is hidden.
    assert_eq!(ids, [1, 3]);
    assert!(body[0]["distance"].as_f64().unwrap() < body[1]["distance"].as_f64().unwrap());
    assert_eq!(client.get("/articles/semantic").send().await.status(), 400);
}
