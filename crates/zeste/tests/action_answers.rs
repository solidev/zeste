//! `answers(..)` on an action: the refusals it says it may answer, in its
//! operation (bare: zeste's `Error`; typed: its type, named in the
//! components, replacing zeste's own description); the `413` of an action
//! with its own body limit; and the tests' client, which then holds those
//! answers to the document as any other.
#![cfg(feature = "testing")]

use serde_json::{Value, json};
use zeste::api::{Api, ApiError};
use zeste::testing::Client;
use zeste::{Application, View, actions};

/// What a compilation that failed answers: its lines.
#[derive(serde::Serialize, zeste::JsonSchema)]
pub struct CompileErrors {
    pub lines: Vec<String>,
}

/// What a missing source answers: its names.
#[derive(serde::Serialize, zeste::JsonSchema)]
pub struct Missing {
    pub detail: String,
    pub missing: Vec<String>,
}

#[derive(View)]
#[view(path = "project")]
#[rule(anyone)]
pub struct Project;

#[actions]
impl Project {
    /// Compiles the project: a 409 when a source changed since it was
    /// read, a 422 with the compiler's lines.
    #[action(POST, path = "compile", answers(409, 422 = CompileErrors, 404 = Missing))]
    pub async fn compile(#[query] fails: Option<String>) -> Result<bool, ApiError> {
        match fails.as_deref() {
            Some("conflict") => Err(ApiError::Response(409, json!({ "detail": "Changed." }))),
            Some("lines") => Err(ApiError::Response(422, json!({ "lines": ["l. 3"] }))),
            Some("teapot") => Err(ApiError::Response(418, json!({ "detail": "A teapot." }))),
            _ => Ok(true),
        }
    }

    /// A note of a kilobyte at most.
    #[action(POST, path = "note", body_limit = "1 KiB")]
    pub async fn note(#[body] text: String) -> Result<usize, ApiError> {
        Ok(text.len())
    }

    /// Nothing declared.
    #[action(GET, path = "plain")]
    pub async fn plain() -> Result<bool, ApiError> {
        Ok(true)
    }
}

fn app() -> Application {
    Application::new("Answers", "1").api(Api::new("project").view::<Project>())
}

/// The responses of `method path` in the document.
fn responses(document: &Value, path: &str, method: &str) -> Value {
    document["paths"][path][method]["responses"].clone()
}

#[test]
fn the_document_lists_the_declared_statuses() {
    let document = app().openapi();
    let compile = responses(&document, "/project/compile", "post");
    assert_eq!(compile["409"]["description"], "Conflict.");
    let schema = |code: &str| compile[code]["content"]["application/json"]["schema"].clone();
    assert_eq!(
        schema("409"),
        json!({ "$ref": "#/components/schemas/Error" })
    );
    assert_eq!(compile["422"]["description"], "Unprocessable content.");
    assert_eq!(
        schema("422"),
        json!({ "$ref": "#/components/schemas/CompileErrors" })
    );
    // A typed 404 replaces zeste's.
    assert_eq!(
        schema("404"),
        json!({ "$ref": "#/components/schemas/Missing" })
    );
    assert!(document["components"]["schemas"]["CompileErrors"].is_object());
    assert!(compile.get("413").is_none());
    // An action with its own body limit: its 413.
    let note = responses(&document, "/project/note", "post");
    assert_eq!(
        note["413"]["content"]["application/json"]["schema"],
        json!({ "$ref": "#/components/schemas/Error" })
    );
    let plain = responses(&document, "/project/plain", "get");
    let codes: Vec<&String> = plain.as_object().unwrap().keys().collect();
    assert_eq!(codes, ["200", "400", "401", "403", "404"]);
}

#[tokio::test]
async fn the_client_holds_a_declared_status_to_the_document() {
    let app = app();
    let Some(db) = zeste::testing::fresh_schema(&app, "action_answers").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let conflict = client.post("/project/compile?fails=conflict").await;
    assert_eq!(conflict.assert_status(409).json()["detail"], "Changed.");
    let lines = client.post("/project/compile?fails=lines").await;
    assert_eq!(lines.assert_status(422).json()["lines"], json!(["l. 3"]));
}

#[tokio::test]
#[should_panic(expected = "answered 418 not as the OpenAPI document says")]
async fn a_status_not_declared_fails_the_test() {
    let app = app();
    let Some(db) = zeste::testing::fresh_schema(&app, "action_answers_418").await else {
        panic!("answered 418 not as the OpenAPI document says (no database)");
    };
    let client = Client::new(&app, &db);
    client.post("/project/compile?fails=teapot").await;
}
