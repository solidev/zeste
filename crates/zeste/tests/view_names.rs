//! A view's parameters under the names a resource's list reads
//! (`search`, `page_size`…): a view has no list, so they are its own,
//! declared and in its document. No database.
#![cfg(feature = "testing")]

use serde_json::Value;
use zeste::api::{ApiError, Ctx};
use zeste::testing::Client;
use zeste::{Application, Parameters, View, actions};

// ANCHOR: view
/// What the directory's list reads.
#[derive(Debug, Parameters)]
pub struct Listed {
    /// How many entries a page holds.
    #[parameter(default = 20)]
    pub page_size: u32,
    /// The entries' page, from 1.
    #[parameter(default = 1)]
    pub page: u32,
}

/// The directory, as the first version of the API answered it.
#[derive(View)]
#[view(path = "v1/directory", parameters(Listed))]
#[rule(anyone)]
pub struct Directory;

#[actions]
impl Directory {
    /// The entries whose name holds `search`.
    #[action(GET, path = "")]
    pub async fn entries(ctx: &Ctx, #[query] search: Option<String>) -> Result<String, ApiError> {
        let Listed { page_size, page } = ctx.parameters::<Listed>();
        let search = search.unwrap_or_default();
        Ok(format!("{search}, {page_size} a page, page {page}"))
    }
}
// ANCHOR_END: view

/// Every other name a list reads, by `#[query]`.
#[derive(View)]
#[view(path = "names")]
#[rule(anyone)]
pub struct Names;

#[actions]
impl Names {
    #[action(GET, path = "")]
    #[allow(clippy::too_many_arguments, reason = "every name, in one action")]
    pub async fn all(
        _ctx: &Ctx,
        #[query] limit: Option<i64>,
        #[query] offset: Option<i64>,
        #[query] cursor: Option<String>,
        #[query] ordering: Option<String>,
        #[query] fields: Option<String>,
        #[query] omit: Option<String>,
        #[query] include: Option<String>,
        #[query] format: Option<String>,
        #[query] export: Option<String>,
    ) -> Result<Vec<String>, ApiError> {
        let numbers = [limit, offset].map(|n| n.map(|n| n.to_string()));
        let texts = [cursor, ordering, fields, omit, include, format, export];
        Ok(numbers.into_iter().chain(texts).flatten().collect())
    }
}

fn app() -> Application {
    Application::new("Names", "1").api(
        zeste::api::Api::new("names")
            .view::<Directory>()
            .view::<Names>(),
    )
}

#[tokio::test]
async fn a_view_reads_them() {
    // Never connected: no action reads it.
    let db = zeste::prelude::Db::connect("postgres://nobody@127.0.0.1:1/none").unwrap();
    let client = Client::new(&app(), &db);
    let answer = client
        .get("/v1/directory?search=pri&page_size=5&page=2")
        .send()
        .await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    assert_eq!(answer.json(), "pri, 5 a page, page 2");
    let refused = client.get("/v1/directory?page_size=many").send().await;
    assert_eq!(refused.status(), 400);
    let answer = client
        .get(
            "/names?limit=1&offset=2&cursor=c&ordering=o&fields=f&omit=m&include=i&format=csv&export=x",
        )
        .send()
        .await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    let expected = ["1", "2", "c", "o", "f", "m", "i", "csv", "x"];
    assert_eq!(answer.json(), serde_json::json!(expected));
}

#[test]
fn its_document_lists_them_once() {
    let document = app().openapi();
    let names = |path: &str| -> Vec<String> {
        let list = &document["paths"][path]["get"]["parameters"];
        list.as_array()
            .unwrap()
            .iter()
            .filter(|p| p["in"] == "query")
            .map(|p| p["name"].as_str().unwrap().to_owned())
            .collect()
    };
    let mut listed = names("/v1/directory");
    listed.sort();
    assert_eq!(listed, ["page", "page_size", "search"]);
    assert_eq!(names("/names").len(), 9);
    let described = document["paths"]["/v1/directory"]["get"]["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p: &Value| p["description"] == "How many entries a page holds.");
    assert!(described);
}
