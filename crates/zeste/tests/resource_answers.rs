//! `answers(..)` on a resource: what its hooks refuse a write with, on each
//! of its writes in the document and on no read; a deletion's 409 beside
//! zeste's own; the tests' client, which then holds those answers to the
//! document. On PostgreSQL.
#![cfg(feature = "testing")]

use serde_json::{Value, json};
use zeste::api::{Api, ApiError, Ctx, Deleted, Writes};
use zeste::prelude::*;
use zeste::testing::Client;
use zeste::{Application, Input, Resource, Serializer};

#[derive(Debug, Clone, Model)]
#[model(table = "ra_page")]
pub struct Page {
    pub id: i64,
    pub title: String,
}

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Page)]
pub struct PageOut {
    pub id: Option<i64>,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Input)]
#[input(model = Page)]
pub struct PageIn {
    pub title: Option<String>,
}

/// Who holds the page.
#[derive(serde::Serialize, zeste::JsonSchema)]
pub struct Held {
    pub by: String,
}

// ANCHOR: answers
#[derive(Resource)]
#[resource(model = Page, path = "pages", out = PageOut, input = PageIn, delete, hooks,
    answers(409, 423 = Held))]
#[rule(anyone)]
pub struct PageResource;

impl Writes for PageResource {
    async fn updating(
        _ctx: &Ctx,
        current: &Page,
        _input: &PageIn,
        _partial: bool,
        update: Update<Page>,
    ) -> Result<Update<Page>, ApiError> {
        if current.title == "changed" {
            let detail = "Somebody else wrote since.";
            return Err(ApiError::Response(409, json!({ "detail": detail })));
        }
        Ok(update)
    }
    // ANCHOR_END: answers

    async fn creating(
        _ctx: &Ctx,
        input: &PageIn,
        insert: Insert<Page>,
    ) -> Result<Insert<Page>, ApiError> {
        match input.title.as_deref() {
            Some("held") => Err(ApiError::Response(423, json!({ "by": "Ada" }))),
            Some("teapot") => Err(ApiError::Response(418, json!({ "detail": "A teapot." }))),
            _ => Ok(insert),
        }
    }

    async fn deleting(_ctx: &Ctx, _id: i64) -> Result<Deleted, ApiError> {
        Err(ApiError::Response(409, json!({ "detail": "Published." })))
    }
}

fn app() -> Application {
    Application::new("Answers", "1").api(Api::new("pages").resource::<PageResource>())
}

async fn client(schema: &str) -> Option<Client> {
    let app = app();
    let db = zeste::testing::fresh_schema(&app, schema).await?;
    let tables = [zeste::schema::Table::of::<Page>()];
    db.batch_execute(&zeste::schema::ddl(&tables))
        .await
        .unwrap();
    db.batch_execute("INSERT INTO ra_page (id, title) VALUES (10, 'changed')")
        .await
        .unwrap();
    Some(Client::new(&app, &db))
}

#[test]
fn each_write_lists_them_and_no_read() {
    let document = app().openapi();
    let schema = |path: &str, method: &str, code: &str| -> Value {
        let responses = &document["paths"][path][method]["responses"];
        responses[code]["content"]["application/json"]["schema"].clone()
    };
    let named = |name: &str| json!({ "$ref": format!("#/components/schemas/{name}") });
    for (path, method) in [
        ("/pages", "post"),
        ("/pages/{id}", "put"),
        ("/pages/{id}", "patch"),
    ] {
        assert_eq!(schema(path, method, "409"), named("Error"), "{method}");
        assert_eq!(schema(path, method, "423"), named("Held"), "{method}");
    }
    // A deletion has a 409 of zeste's: either body.
    assert_eq!(
        schema("/pages/{id}", "delete", "409"),
        json!({ "anyOf": [named("Referenced"), named("Error")] })
    );
    assert_eq!(schema("/pages", "get", "409"), Value::Null);
    assert_eq!(schema("/pages/{id}", "get", "423"), Value::Null);
}

#[tokio::test]
async fn the_client_holds_them_to_the_document() {
    let Some(client) = client("resource_answers").await else {
        return;
    };
    let body = json!({ "title": "new" });
    client
        .patch("/pages/10")
        .json(&body)
        .await
        .assert_status(409);
    client.delete("/pages/10").await.assert_status(409);
    let held = client
        .post("/pages")
        .json(&json!({ "title": "held" }))
        .await;
    assert_eq!(held.assert_status(423).json()["by"], "Ada");
    client.post("/pages").json(&body).await.assert_status(201);

    // One it does not name still fails its test.
    let teapot = client
        .post("/pages")
        .json(&json!({ "title": "teapot" }))
        .send();
    let refused = tokio::spawn(teapot).await.unwrap_err().into_panic();
    let said = refused.downcast_ref::<String>().unwrap();
    assert!(said.contains("answered 418 not as the OpenAPI"), "{said}");
}
