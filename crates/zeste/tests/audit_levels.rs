//! What the audit log keeps of a resource: its writes with their body and
//! not its reads (`write_bodies`, in the application or as the resource's
//! option), an action taken out (`skip_action`), a wrong name said by the
//! check. On PostgreSQL.
#![cfg(all(feature = "testing", feature = "audit"))]

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use zeste::api::{Api, ApiError, BoxFuture, Ctx};
use zeste::audit::{Audit, Entry, Level, Sink};
use zeste::prelude::*;
use zeste::testing::Client;
use zeste::{Application, Input, Resource, Serializer, actions};

#[derive(Debug, Clone, Model)]
#[model(table = "al_article")]
pub struct Article {
    pub id: i64,
    pub title: String,
}

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Article)]
pub struct ArticleOut {
    pub id: Option<i64>,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Input)]
#[input(model = Article)]
pub struct ArticleIn {
    pub title: Option<String>,
}

#[derive(Resource)]
#[resource(model = Article, path = "articles", out = ArticleOut, input = ArticleIn, actions)]
#[rule(anyone)]
pub struct ArticleResource;

#[actions]
impl ArticleResource {
    /// What a text gives, kept nowhere.
    #[action(POST)]
    pub async fn preview(_ctx: &Ctx, #[body] text: String) -> Result<usize, ApiError> {
        Ok(text.len())
    }
}

/// The same, its level said by itself.
#[derive(Resource)]
#[resource(model = Article, path = "notes", out = ArticleOut, input = ArticleIn,
    options(audit = "write_bodies"))]
#[rule(anyone)]
pub struct NoteResource;

/// Not in the application.
#[derive(Resource)]
#[resource(model = Article, path = "others", out = ArticleOut)]
#[rule(anyone)]
pub struct OtherResource;

/// An operation, and the body kept.
type Logged = (String, Option<Value>);

#[derive(Clone, Default)]
struct Kept(Arc<Mutex<Vec<Logged>>>);

impl Sink for Kept {
    fn write<'a>(&'a self, _: &'a Db, entries: &'a [Entry]) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let entries = entries
                .iter()
                .map(|e| (e.operation.to_owned(), e.data.clone()));
            self.0.lock().unwrap().extend(entries);
            Ok(())
        })
    }
}

fn app(audit: Audit) -> Application {
    let api = Api::new("press")
        .resource::<ArticleResource>()
        .resource::<NoteResource>();
    Application::new("Press", "1").api(api).with(audit)
}

/// What is logged of a list, a retrieve, a creation and a preview of
/// `path`.
async fn logged(audit: Audit, schema: &str, path: &str) -> Option<Vec<Logged>> {
    let kept = Kept::default();
    let audit = audit.sink(kept.clone());
    let app = app(audit.clone());
    let db = zeste::testing::fresh_schema(&app, schema).await?;
    let tables = [zeste::schema::Table::of::<Article>()];
    db.batch_execute(&zeste::schema::ddl(&tables))
        .await
        .unwrap();
    let client = Client::new(&app, &db);
    client.get(path).await.assert_status(200);
    let created = client.post(path).json(&json!({ "title": "One" })).await;
    created.assert_status(201);
    client.get(&format!("{path}/1")).await.assert_status(200);
    if path == "/articles" {
        let preview = client.post("/articles/preview").json(&"text").await;
        preview.assert_status(200);
    }
    audit.flush().await;
    let kept = kept.0.lock().unwrap().clone();
    Some(kept)
}

fn entry(operation: &str, body: Value) -> Logged {
    (operation.to_owned(), Some(body))
}

#[tokio::test]
async fn the_writes_with_their_body_and_not_the_reads() {
    let audit = Audit::new().write_bodies::<ArticleResource>();
    let Some(found) = logged(audit, "al_writes", "/articles").await else {
        return;
    };
    let created = entry("create", json!({ "title": "One" }));
    assert_eq!(found, [created.clone(), entry("preview", json!("text"))]);

    let audit = Audit::new()
        .write_bodies::<ArticleResource>()
        .skip_action::<ArticleResource>("preview");
    let found = logged(audit, "al_skipped", "/articles").await.unwrap();
    assert_eq!(found, std::slice::from_ref(&created));

    // The resource's own option.
    let found = logged(Audit::new(), "al_option", "/notes").await.unwrap();
    assert_eq!(found, [created]);

    // Every call, but an operation.
    let audit = Audit::new()
        .level::<ArticleResource>(Level::NoBody)
        .skip_action::<ArticleResource>("list");
    let found = logged(audit, "al_operation", "/articles").await.unwrap();
    let names: Vec<&str> = found.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["create", "retrieve", "preview"]);
}

#[test]
fn a_wrong_action_is_said() {
    let problems = |audit: Audit| {
        let found = zeste::testing::problems(&app(audit));
        found
            .into_iter()
            .filter(|problem| problem.contains("audit log"))
            .collect::<Vec<String>>()
    };
    let right = Audit::new()
        .skip_action::<ArticleResource>("preview")
        .skip_action::<ArticleResource>("partial_update");
    assert_eq!(problems(right), Vec::<String>::new());
    let wrong = Audit::new()
        .skip_action::<ArticleResource>("previw")
        .skip_action::<OtherResource>("list");
    assert_eq!(
        problems(wrong),
        [
            "the audit log's `skip_action::<ArticleResource>(\"previw\")`: `ArticleResource` has \
             no such action (it has list, create, retrieve, update, partial_update, destroy, \
             preview)",
            "the audit log's `skip_action::<OtherResource>(\"list\")`: `OtherResource` is not \
             mounted in the application",
        ]
    );
}
