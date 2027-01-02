//! A name that is a Rust keyword is written `r#move`, and is `move`
//! everywhere a client sees it: an action's address and its name in the
//! document, a `#[query]` parameter, an export's column.
#![cfg(feature = "testing")]

use serde_json::json;
use zeste::api::{AnyJson, Api, ApiError, Ctx};
use zeste::prelude::*;
use zeste::testing::Client;
use zeste::{Application, Resource, actions};

#[derive(Debug, Clone, Model)]
#[model(table = "rn_box")]
pub struct Crate {
    pub id: CrateId,
    pub r#type: String,
}

#[zeste::serializer(model = Crate, fields = all)]
pub struct CrateOut;

#[derive(zeste::Export)]
#[export(of = CrateOut)]
pub struct CrateCsv {
    #[column(label = "Type")]
    pub r#type: zeste::api::export::Column,
}

#[derive(Resource)]
#[resource(model = Crate, path = "crates", out = CrateOut, exports(CrateCsv), actions)]
#[rule(anyone)]
pub struct Crates;

#[actions]
impl Crates {
    /// Moves a crate.
    #[action(POST)]
    pub async fn r#move(
        _ctx: &Ctx,
        object: Crate,
        #[query] r#in: i64,
    ) -> Result<AnyJson, ApiError> {
        Ok(AnyJson(json!({ "moved": object.r#type, "in": r#in })))
    }

    /// Counts a type.
    #[action(GET, path = "count/{kind}")]
    pub async fn count(_ctx: &Ctx, #[path] kind: String) -> Result<AnyJson, ApiError> {
        Ok(AnyJson(json!({ "type": kind })))
    }
}

#[tokio::test]
async fn a_keyword_is_named_without_its_mark() {
    let app = Application::new("Raw", "1")
        .api(Api::new("v1").resource::<Crates>())
        .with(zeste::api::export::Csv::new());
    let document = app.openapi().to_string();
    assert!(document.contains("/crates/{id}/move"), "{document}");
    assert!(!document.contains("r#"), "{document}");

    let Some(db) = zeste::testing::fresh_schema(&app, "raw_names").await else {
        return;
    };
    let table = zeste::schema::Table::of::<Crate>();
    db.batch_execute(&zeste::schema::ddl(&[table]))
        .await
        .unwrap();
    db.batch_execute("INSERT INTO rn_box (\"type\") VALUES ('wood')")
        .await
        .unwrap();
    let client = Client::new(&app, &db);
    let moved = client.post("/crates/1/move?in=3").await;
    assert_eq!(moved.json(), json!({ "moved": "wood", "in": 3 }));
    let count = client.get("/crates/count/wood").await;
    assert_eq!(count.json(), json!({ "type": "wood" }));
    let csv = client.get("/crates?format=csv").await.text();
    assert!(csv.contains("Type") && csv.contains("wood"), "{csv}");
}
