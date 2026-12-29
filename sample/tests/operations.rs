//! `#[resource(without(..))]`: the operations a resource does not answer.
//! Three resources over the stations, each without some of the six; what
//! they answer, the `Allow` of their 405s, and their OpenAPI document. On
//! PostgreSQL (see `common/mod.rs`), through the tests' client.

use sample::api::network::stations::{StationIn, StationOut};
use sample::network::Station;
use serde_json::json;
use zeste::Resource;
use zeste::testing::{Client, RequestBuilder, Test};

/// Update without create: a DRF view of `UpdateModelMixin` and no
/// `CreateModelMixin`. Anyone reads.
#[derive(Resource)]
#[resource(model = Station, path = "edits", out = StationOut, input = StationIn, without(create))]
#[rule(staff)]
#[rule(anyone, actions(list, retrieve))]
pub struct Edits;

/// No list, no destroy, no PATCH; for the staff only.
#[derive(Resource)]
#[resource(model = Station, path = "entries", out = StationOut, input = StationIn, delete,
           without(list, destroy, partial_update))]
#[rule(staff)]
#[rule(authenticated, actions(retrieve))]
pub struct Entries;

/// No retrieve, no PUT.
#[derive(Resource)]
#[resource(model = Station, path = "patches", out = StationOut, input = StationIn,
           without(retrieve, update))]
#[rule(staff)]
pub struct Patches;

fn app() -> zeste::Application {
    sample::bare_app().api(
        zeste::api::Api::new("operations")
            .resource::<Edits>()
            .resource::<Entries>()
            .resource::<Patches>(),
    )
}

const STAFF: &str = "staff-token";
const ALICE: &str = "alice-token";

/// A request with the body its method needs.
fn call(client: &Client, method: &str, uri: &str) -> RequestBuilder {
    let request = client.request(method, uri);
    match method {
        "PATCH" => request.json(&json!({ "platforms": 9 })),
        "POST" | "PUT" => request.json(&json!({})),
        _ => request,
    }
}

#[zeste::test(seed = "../seed.sql", app = app())]
async fn what_a_resource_does_not_answer_is_a_405(t: Test) {
    let (staff, alice, anyone) = (t.client().token(STAFF), t.client().token(ALICE), t.client());
    let not_allowed = json!({ "detail": "Method not allowed." });

    // Each operation taken away. The rules first, as DRF checks the
    // permissions before it answers 405: the staff, whose rule gives
    // everything, get the 405, with the methods its path has; Alice, whom
    // no rule gives it, a 403; a caller not signed in a 401.
    for (method, uri, allow) in [
        ("POST", "/edits", "GET"),
        ("DELETE", "/edits/1", "GET, PUT, PATCH"),
        ("GET", "/entries", "POST"),
        ("PATCH", "/entries/1", "GET, PUT"),
        ("DELETE", "/entries/1", "GET, PUT"),
        ("GET", "/patches/1", "PATCH"),
        ("PUT", "/patches/1", "PATCH"),
    ] {
        let answer = call(&staff, method, uri).await;
        assert_eq!(
            (answer.status(), answer.header("allow"), &answer.json()),
            (405, Some(allow), &not_allowed),
            "staff {method} {uri}"
        );
        call(&alice, method, uri).await.assert_status(403);
        call(&anyone, method, uri).await.assert_status(401);
    }

    // What is left works, under its rules.
    anyone.get("/edits").await.assert_status(200);
    call(&staff, "PATCH", "/edits/1").await.assert_status(200);
    call(&alice, "PATCH", "/edits/1").await.assert_status(403);
    alice.get("/entries/1").await.assert_status(200);
    call(&alice, "PUT", "/entries/1").await.assert_status(403);
    // An empty body: read, so refused by the input, not by a 405.
    call(&staff, "POST", "/entries").await.assert_status(400);
    staff.get("/patches").await.assert_status(200);
    let patched = call(&staff, "PATCH", "/patches/1").await;
    assert_eq!(patched.assert_status(200).json()["platforms"], json!(9));
}

#[test]
fn the_document_lists_only_what_a_resource_answers() {
    let document = app().openapi();
    let methods = |path: &str| -> Vec<String> {
        let mut methods: Vec<String> = document["paths"][path]
            .as_object()
            .map(|path| path.keys().cloned().collect())
            .unwrap_or_default();
        methods.sort();
        methods
    };
    assert_eq!(methods("/edits"), ["get"]);
    assert_eq!(methods("/edits/{id}"), ["get", "patch", "put"]);
    assert_eq!(methods("/entries"), ["post"]);
    assert_eq!(methods("/entries/{id}"), ["get", "put"]);
    assert_eq!(methods("/patches"), ["get", "post"]);
    assert_eq!(methods("/patches/{id}"), ["patch"]);
}
