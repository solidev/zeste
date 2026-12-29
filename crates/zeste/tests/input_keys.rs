//! `fk = false` on a generated input (`#[zeste::input]`): on the struct,
//! no key field is checked by the input, a field says `fk` to check its
//! own; on a field, that field's check is off. A key that is not checked
//! reaches the database, whose foreign key refuses a missing row (a 400
//! that names the constraint); a checked one answers DRF's sentence. On
//! PostgreSQL for the answers.
#![cfg(feature = "testing")]

use serde_json::{Value, json};
use zeste::Resource;
use zeste::api::Api;
use zeste::prelude::*;
use zeste::testing::Client;

#[derive(Debug, Clone, Model)]
#[model(table = "fkoff_line")]
pub struct Line {
    pub id: LineId,
    pub name: String,
}

#[derive(Debug, Clone, Model)]
#[model(table = "fkoff_depot")]
pub struct Depot {
    pub id: DepotId,
    pub name: String,
}

#[derive(Debug, Clone, Model)]
#[model(table = "fkoff_stop")]
pub struct Stop {
    pub id: StopId,
    pub name: String,
    #[fk(Line)]
    pub line_id: LineId,
    #[fk(Depot)]
    pub depot_id: DepotId,
}

#[zeste::serializer(model = Stop, fields = all)]
pub struct StopOut;

/// No key checked but the depot.
#[zeste::input(model = Stop, fields = all, fk = false)]
pub struct StopIn {
    #[input(fk)]
    pub depot_id: _,
}

/// Every key checked but the line.
#[zeste::input(model = Stop, fields = all)]
pub struct StopLineOffIn {
    #[input(fk = false)]
    pub line_id: _,
}

#[derive(Resource)]
#[resource(model = Stop, path = "stops", out = StopOut, input = StopIn)]
#[rule(anyone)]
pub struct StopResource;

#[derive(Resource)]
#[resource(model = Stop, path = "line_off", out = StopOut, input = StopLineOffIn)]
#[rule(anyone)]
pub struct LineOffResource;

/// The fields whose keys the input reads in the database.
fn checked<I: zeste::api::input::Input>() -> Vec<&'static str> {
    I::foreign_keys().into_iter().map(|k| k.field).collect()
}

#[test]
fn the_keys_the_input_checks() {
    assert_eq!(checked::<StopIn>(), ["depot"]);
    assert_eq!(checked::<StopLineOffIn>(), ["depot"]);
}

fn app() -> zeste::Application {
    zeste::Application::new("Keys", "1").api(
        Api::new("network")
            .resource::<StopResource>()
            .resource::<LineOffResource>(),
    )
}

async fn database(schema: &str) -> Option<(zeste::Application, Db)> {
    let app = app();
    let db = zeste::testing::fresh_schema(&app, schema).await?;
    let tables = [
        zeste::schema::Table::of::<Line>(),
        zeste::schema::Table::of::<Depot>(),
        zeste::schema::Table::of::<Stop>(),
    ];
    db.batch_execute(&zeste::schema::ddl(&tables))
        .await
        .unwrap();
    db.batch_execute(
        "INSERT INTO fkoff_line (id, name) VALUES (1, 'A');
         INSERT INTO fkoff_depot (id, name) VALUES (1, 'North');",
    )
    .await
    .unwrap();
    Some((app, db))
}

/// The status and body of a creation.
async fn post(client: &Client, path: &str, body: Value) -> (u16, Value) {
    let answer = client.post(path).json(&body).unchecked().await;
    (answer.status(), answer.json())
}

#[tokio::test]
async fn an_unchecked_key_reaches_the_database() {
    let Some((app, db)) = database("fkoff_answers").await else {
        return;
    };
    let client = Client::new(&app, &db);
    for path in ["/stops", "/line_off"] {
        let missing_line = json!({ "name": "Gare", "line": 9, "depot": 1 });
        let (status, body) = post(&client, path, missing_line).await;
        assert_eq!(status, 400, "{path}: {body}");
        let text = body.to_string();
        assert!(
            text.contains("A referenced object does not exist") && text.contains("line_id"),
            "{path}: the constraint, not the field: {body}"
        );
        let missing_depot = json!({ "name": "Gare", "line": 9, "depot": 9 });
        let (status, body) = post(&client, path, missing_depot).await;
        assert_eq!(status, 400, "{path}: {body}");
        assert_eq!(
            body,
            json!({ "depot": ["Invalid pk \"9\" - object does not exist."] }),
            "{path}: the checked key, before the database"
        );
        let fine = json!({ "name": "Gare", "line": 1, "depot": 1 });
        assert_eq!(post(&client, path, fine).await.0, 201, "{path}");
    }
}
