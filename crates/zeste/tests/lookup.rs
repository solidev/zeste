//! A resource whose URLs name an object by another field than its key
//! (`#[resource(lookup = slug)]`, DRF's `lookup_field`): read, changed,
//! deleted and given to an object action by its slug; the OpenAPI
//! document's `{id}` a text; `zeste check` refusing a field that is not
//! unique. On PostgreSQL.
#![cfg(feature = "testing")]

use zeste::api::{Api, ApiError, Ctx};
use zeste::prelude::*;
use zeste::testing::Client;
use zeste::{Application, Input, Resource, Serializer, actions};

#[derive(Debug, Clone, Model)]
#[model(table = "lk_article")]
pub struct Article {
    pub id: i64,
    #[column(max_length = 50, unique)]
    pub slug: String,
    #[column(max_length = 100)]
    pub title: String,
    #[column(max_length = 100)]
    pub section: String,
}

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Article)]
pub struct ArticleOut {
    pub id: Option<i64>,
    pub slug: Option<String>,
    pub title: Option<String>,
}

#[derive(Debug, Input)]
#[input(model = Article)]
pub struct ArticleIn {
    pub slug: Option<String>,
    pub title: Option<String>,
    pub section: Option<String>,
}

/// The articles, by their slug.
#[derive(Resource)]
#[resource(model = Article, path = "articles", out = ArticleOut, input = ArticleIn,
           delete, actions, lookup = slug)]
#[rule(anyone)]
pub struct Articles;

#[actions]
impl Articles {
    /// Its title, shouted.
    #[action(GET)]
    pub async fn shout(_ctx: &Ctx, article: Article) -> Result<String, ApiError> {
        Ok(article.title.to_uppercase())
    }
}

/// The same table, by a column that is not unique.
#[derive(Resource)]
#[resource(model = Article, path = "sections", out = ArticleOut, lookup = section)]
#[rule(anyone)]
pub struct BySection;

fn app() -> Application {
    Application::new("Lookup", "1").api(Api::new("articles").resource::<Articles>())
}

#[tokio::test]
async fn an_object_by_its_slug() {
    let app = app();
    let Some(db) = zeste::testing::fresh_schema(&app, "lookup_slug").await else {
        return;
    };
    db.batch_execute(&zeste::schema::ddl(
        &[zeste::schema::Table::of::<Article>()],
    ))
    .await
    .unwrap();
    db.batch_execute(
        "INSERT INTO lk_article (id, slug, title, section) VALUES
           (1, 'talc', 'Talc', 'minerals'), (2, 'mica', 'Mica', 'minerals')",
    )
    .await
    .unwrap();
    let client = Client::new(&app, &db);
    let talc = client.get("/articles/talc").await;
    assert_eq!(talc.json()["id"], 1);
    assert_eq!(client.get("/articles/1").unchecked().await.status(), 404);
    assert_eq!(client.get("/articles/talc/shout").await.json(), "TALC");
    let renamed = client
        .patch("/articles/mica")
        .json(&serde_json::json!({ "title": "Muscovite" }))
        .await;
    assert_eq!(renamed.json()["title"], "Muscovite");
    // A new slug: the old URL is gone, the new one answers.
    client
        .patch("/articles/mica")
        .json(&serde_json::json!({ "slug": "muscovite" }))
        .await;
    assert_eq!(client.get("/articles/mica").unchecked().await.status(), 404);
    assert_eq!(client.delete("/articles/muscovite").await.status(), 204);
    let left = client.get("/articles").await.json();
    let rows = left.get("results").unwrap_or(&left);
    assert_eq!(rows.as_array().map(Vec::len), Some(1), "{left}");
}

#[test]
fn the_document_and_zeste_check() {
    let document = app().openapi();
    let id = &document["paths"]["/articles/{id}"]["get"]["parameters"];
    let id = id
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "id")
        .unwrap();
    assert_eq!(id["schema"]["type"], "string", "{id}");
    let wrong = Application::new("Lookup", "1")
        .models(zeste::db::migrations::Domain::new(
            "articles",
            "/nowhere",
            vec![zeste::schema::Table::of::<Article>()],
        ))
        .api(Api::new("articles").resource::<BySection>());
    let (problems, _) = wrong.pagination_problems();
    assert_eq!(
        problems,
        [
            "/sections: `lookup = section` names an object by a column that is not unique: two \
          objects could share a URL (`#[column(unique)]`, or a `#[unique(on(section))]`)"
        ]
    );
}
