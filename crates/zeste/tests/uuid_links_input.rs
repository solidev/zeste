//! A many-to-many to a model keyed by UUIDs, written by an input
//! (`#[input(m2m = FOLDER_TAGS)]`): each key sent is checked as a UUID,
//! in JSON and in a form, and one that names no tag is the field's 400,
//! never the database's error. On PostgreSQL.
#![cfg(feature = "testing")]

use serde_json::{Value, json};
use zeste::Resource;
use zeste::api::Api;
use zeste::db::types::Uuid;
use zeste::prelude::*;
use zeste::testing::{Client, Multipart};

#[derive(Debug, Clone, Model)]
#[model(table = "ul_tag", key = Uuid)]
pub struct Tag {
    pub id: TagId,
    #[column(max_length = 20)]
    pub name: String,
}

#[derive(Debug, Clone, Model)]
#[model(table = "ul_folder")]
#[m2m(name = tags, model = Tag, through = "ul_folder_tags", from = "folder_id", to = "tag_id")]
pub struct Folder {
    pub id: FolderId,
    #[column(max_length = 20)]
    pub name: String,
}

#[zeste::serializer(model = Folder, fields = all)]
pub struct FolderOut {
    #[m2m_ids(hop = FOLDER_TAGS)]
    pub tags: Option<Vec<TagId>>,
}

#[zeste::input(model = Folder, fields = all)]
pub struct FolderIn {
    #[input(m2m = FOLDER_TAGS)]
    pub tags: Option<Vec<TagId>>,
}

#[derive(Resource)]
#[resource(model = Folder, path = "folders", out = FolderOut, input = FolderIn)]
#[rule(anyone)]
pub struct FolderResource;

/// The tags' key type is the one checked.
#[test]
fn a_uuid_link_is_checked_as_uuids() {
    use zeste::api::input::Input;
    let keys = FolderIn::foreign_keys();
    assert_eq!(
        (keys[0].field, keys[0].sql_type, keys[0].many),
        ("tags", "uuid", true)
    );
}

const RED: &str = "00000000-0000-0000-0000-000000000065";
const BLUE: &str = "00000000-0000-0000-0000-000000000066";
const NONE: &str = "00000000-0000-0000-0000-000000000099";

async fn database(schema: &str) -> Option<(zeste::Application, Db)> {
    let app =
        zeste::Application::new("Links", "1").api(Api::new("files").resource::<FolderResource>());
    let db = zeste::testing::fresh_schema(&app, schema).await?;
    let tables = [
        zeste::schema::Table::of::<Tag>(),
        zeste::schema::Table::of::<Folder>(),
    ];
    db.batch_execute(&zeste::schema::ddl(&tables))
        .await
        .unwrap();
    db.batch_execute(&format!(
        "INSERT INTO ul_tag (id, name) VALUES ('{RED}', 'red'), ('{BLUE}', 'blue');"
    ))
    .await
    .unwrap();
    Some((app, db))
}

/// The tags of an answer, in order.
fn tags(body: &Value) -> Vec<String> {
    let mut tags: Vec<String> = serde_json::from_value(body["tags"].clone()).unwrap_or_default();
    tags.sort();
    tags
}

#[tokio::test]
async fn uuid_links_written_in_json_and_in_a_form() {
    let Some((app, db)) = database("uuid_links_input").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let answer = client
        .post("/folders")
        .json(&json!({ "name": "a", "tags": [RED, BLUE] }))
        .await;
    assert_eq!(answer.status(), 201, "{}", answer.json());
    assert_eq!(tags(&answer.json()), [RED, BLUE]);

    let form = Multipart::new()
        .text("name", "b")
        .text("tags", RED)
        .text("tags", BLUE);
    let answer = client.post("/folders").multipart(form).await;
    assert_eq!(answer.status(), 201, "{}", answer.json());
    assert_eq!(tags(&answer.json()), [RED, BLUE]);

    let answer = client
        .post("/folders")
        .json(&json!({ "name": "c", "tags": [RED, NONE] }))
        .unchecked()
        .await;
    assert_eq!(answer.status(), 400, "{}", answer.json());
    assert_eq!(
        answer.json(),
        json!({ "tags": [format!("Invalid pk \"{NONE}\" - object does not exist.")] })
    );
}
