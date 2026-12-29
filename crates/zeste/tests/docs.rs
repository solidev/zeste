//! The OpenAPI document's titles and groups, the documents cut by domain
//! and by user, `check`'s word on an operation that does not say who may
//! call it, and the docs plugin's routes (served by axum, on PostgreSQL).
#![cfg(all(feature = "axum", feature = "docs"))]

use axum::body::Body;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use zeste::api::{Api, ApiError, AppState, Authenticate, BoxFuture, Ctx, Identity};
use zeste::prelude::*;
use zeste::{Application, Resource, Serializer, View, actions, endpoint};

#[derive(Debug, Clone, Model)]
#[model(table = "docs_producer")]
pub struct Producer {
    pub id: i64,
    pub name: String,
    pub siret: String,
}

/// Who may read a producer's SIRET: a function of the user.
fn may_read_siret(user: Option<&Identity>) -> bool {
    user.is_some_and(|user| user.id == 7)
}

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Producer)]
pub struct ProducerOut {
    pub id: Option<i64>,
    pub name: Option<String>,
    #[field(readable(with = may_read_siret))]
    pub siret: Option<String>,
}

/// The producers.
#[derive(Resource)]
#[resource(
    model = Producer,
    path = "api/v4/structures/producers",
    out = ProducerOut,
    title = "Producteurs",
    one = "un producteur",
    actions
)]
#[rule(staff)]
#[rule(authenticated, actions(list, retrieve))]
pub struct ProducerResource;

#[actions]
impl ProducerResource {
    #[action(GET)]
    pub async fn sync_count(_ctx: &Ctx) -> Result<i64, ApiError> {
        Ok(0)
    }
}

/// The figures.
#[derive(View)]
#[view(path = "api/v4/figures")]
#[rule(staff)]
pub struct Figures;

#[actions]
impl Figures {
    /// Today's figures.
    #[action(GET, path = "")]
    pub async fn today(_ctx: &Ctx) -> Result<i64, ApiError> {
        Ok(1)
    }
}

/// The time, for anyone.
#[endpoint(GET, path = "clock", rule(anyone))]
pub async fn server_clock(_ctx: &Ctx) -> Result<i64, ApiError> {
    Ok(0)
}

/// `Bearer staff`, `Bearer user`, `Bearer seven`; anything else is
/// refused.
struct Tokens;

impl Authenticate for Tokens {
    fn authenticate<'a>(
        &'a self,
        _: &'a Db,
        authorization: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<Identity>, ApiError>> {
        Box::pin(async move {
            let identity = |id: i64, is_staff| Identity {
                id: id.into(),
                is_staff,
                ..Default::default()
            };
            match authorization {
                None => Ok(None),
                Some("Bearer staff") => Ok(Some(identity(1, true))),
                Some("Bearer user") => Ok(Some(identity(2, false))),
                Some("Bearer seven") => Ok(Some(identity(7, false))),
                Some(_) => Err(ApiError::Unauthorized),
            }
        })
    }
}

fn app(docs: zeste::docs::Docs) -> Application {
    Application::new("Structures", "1")
        .auth(Tokens)
        .api(
            Api::new("structures")
                .title("Les structures")
                .resource::<ProducerResource>()
                .view::<Figures>(),
        )
        .api(Api::new("time").endpoint(server_clock))
        .describe(|document| {
            document.path(
                "/webhook",
                "post",
                json!({ "summary": "A webhook", "tags": ["hooks"], "x-allowed": ["anyone"] }),
            )
        })
        .with(docs)
}

#[test]
fn titles_and_groups() {
    let document = app(zeste::docs::Docs::new()).openapi();
    // One group per domain, its title or its name; the application's own
    // routes in a group of its title. Every tag in one.
    assert_eq!(
        document["x-tagGroups"],
        json!([
            { "name": "Les structures", "tags": ["api/v4/structures/producers", "api/v4/figures"] },
            { "name": "time", "tags": ["clock"] },
            { "name": "Structures", "tags": ["hooks"] },
        ])
    );
    let tags = document["tags"].as_array().unwrap();
    let titles: Vec<&str> = tags
        .iter()
        .map(|t| t["x-displayName"].as_str().unwrap())
        .collect();
    // Given; made from the path's last segment; from the endpoint's
    // function; a tag only an operation names, by itself.
    assert_eq!(titles, ["Producteurs", "Figures", "Server clock", "hooks"]);
    let paths = &document["paths"];
    let summary = |path: &str, method: &str| paths[path][method]["summary"].clone();
    assert_eq!(
        summary("/api/v4/structures/producers", "get"),
        "List producteurs"
    );
    assert_eq!(
        summary("/api/v4/structures/producers/{id}", "get"),
        "Retrieve un producteur"
    );
    // An action without a doc comment: its name, as words.
    assert_eq!(
        summary("/api/v4/structures/producers/sync_count", "get"),
        "Sync count"
    );
    // The operation ids are as they were: the path's.
    assert_eq!(
        paths["/api/v4/structures/producers"]["get"]["operationId"],
        "api/v4/structures/producers_list"
    );
}

#[test]
fn a_field_is_left_out_for_whom_its_function_refuses() {
    let documents = app(zeste::docs::Docs::new()).documents();
    let fields = |user: Option<&Identity>| -> Vec<String> {
        documents.for_user(user)["components"]["schemas"]["ProducerOut"]["properties"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect()
    };
    let (user, seven) = (
        Identity {
            id: 2.into(),
            ..Default::default()
        },
        Identity {
            id: 7.into(),
            ..Default::default()
        },
    );
    assert_eq!(fields(Some(&user)), ["id", "name"]);
    assert_eq!(fields(Some(&seven)), ["id", "name", "siret"]);
    // The whole document has it, said in words.
    let siret = &documents.full()["components"]["schemas"]["ProducerOut"]["properties"]["siret"];
    assert!(
        siret["description"]
            .as_str()
            .unwrap()
            .contains("Only sent to the users allowed to read it.")
    );
}

#[test]
fn an_operation_that_says_not_who_may_call_it_is_reported() {
    let app = Application::new("t", "1").describe(|document| {
        document
            .path("/hook", "post", json!({ "summary": "A hook" }))
            .path(
                "/other",
                "get",
                json!({ "summary": "Other", "x-allowed": ["staf"] }),
            )
    });
    assert_eq!(
        app.document_problems(),
        [
            "POST /hook: its operation in the OpenAPI document does not say who may call it: \
             write `\"x-allowed\": [\"anyone\"]` (or `staff`, `authenticated`, `superuser`, \
             `group(slug)`); the document served to each user leaves it out",
            "GET /other: `x-allowed` names \"staf\", which is none of anyone, authenticated, \
             staff, superuser, group(slug): nobody is let in by it in the document served to \
             each user"
        ]
    );
    // Left out of what each user is served; kept in the whole document.
    let documents = app.documents();
    assert!(
        documents.for_user(None)["paths"]
            .as_object()
            .unwrap()
            .is_empty()
    );
    assert_eq!(documents.full()["paths"].as_object().unwrap().len(), 2);
}

async fn served(docs: zeste::docs::Docs, schema: &str) -> Option<(Application, AppState)> {
    let app = app(docs);
    let db = zeste::testing::fresh_schema(&app, schema).await?;
    let state = app.state(db);
    Some((app, state))
}

/// A GET through the axum router: its status, headers and body.
async fn get(
    app: &Application,
    state: &AppState,
    token: Option<&str>,
    uri: &str,
) -> (u16, Vec<(String, String)>, String) {
    let mut request = axum::http::Request::builder().uri(uri);
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let res = app
        .router(state.clone())
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = res.status().as_u16();
    let headers = res
        .headers()
        .iter()
        .map(|(n, v)| (n.to_string(), v.to_str().unwrap_or("").to_owned()))
        .collect();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        headers,
        String::from_utf8_lossy(&bytes).into_owned(),
    )
}

fn operations(body: &str) -> Vec<String> {
    let document: Value = serde_json::from_str(body).unwrap();
    let mut out: Vec<String> = document["paths"]
        .as_object()
        .unwrap()
        .iter()
        .flat_map(|(path, item)| {
            item.as_object()
                .unwrap()
                .keys()
                .map(move |m| format!("{} {path}", m.to_uppercase()))
        })
        .collect();
    out.sort();
    out
}

#[tokio::test]
async fn the_plugin_serves_each_user_their_document() {
    let Some((app, state)) = served(zeste::docs::Docs::new(), "docs_filtered").await else {
        return;
    };
    let (status, headers, body) = get(&app, &state, None, "/openapi.json").await;
    assert_eq!(status, 200);
    assert_eq!(operations(&body), ["GET /clock", "POST /webhook"]);
    assert!(headers.contains(&("cache-control".to_owned(), "private, no-store".to_owned())));
    let (_, _, body) = get(&app, &state, Some("user"), "/openapi.json").await;
    assert_eq!(
        operations(&body),
        [
            "GET /api/v4/structures/producers",
            "GET /api/v4/structures/producers/{id}",
            "GET /clock",
            "POST /webhook"
        ]
    );
    let (_, _, body) = get(&app, &state, Some("staff"), "/openapi.json").await;
    assert_eq!(operations(&body).len(), 6);
    // Wrong credentials: a 401, not the anonymous document.
    let (status, _, _) = get(&app, &state, Some("nobody"), "/openapi.json").await;
    assert_eq!(status, 401);
    // One domain's, by its name.
    let (status, _, body) = get(&app, &state, Some("staff"), "/openapi/structures.json").await;
    assert_eq!(status, 200);
    assert_eq!(
        operations(&body),
        [
            "GET /api/v4/figures",
            "GET /api/v4/structures/producers",
            "GET /api/v4/structures/producers/sync_count",
            "GET /api/v4/structures/producers/{id}"
        ]
    );
    let (status, _, _) = get(&app, &state, None, "/openapi/nothing.json").await;
    assert_eq!(status, 404);
    // The page: Scalar, pinned and checked by its hash, and the document
    // to load.
    let (status, headers, page) = get(&app, &state, None, "/docs").await;
    assert_eq!(status, 200);
    assert!(headers.contains(&(
        "content-type".to_owned(),
        "text/html; charset=utf-8".to_owned()
    )));
    assert!(page.contains(zeste::docs::SCALAR_URL));
    assert!(page.contains("integrity=\"sha384-"));
    assert!(page.contains(r#""source":"/openapi.json""#));
    assert!(page.contains(r#"{"name":"structures","title":"Les structures"}"#));
    let (status, _, page) = get(&app, &state, None, "/docs/structures").await;
    assert_eq!(status, 200);
    assert!(page.contains(r#""source":"/openapi/structures.json""#));
    assert!(page.contains("<title>Structures: Les structures</title>"));
    let (status, _, _) = get(&app, &state, None, "/docs/nothing").await;
    assert_eq!(status, 404);
    // The plugin's routes are not in the document.
    assert!(app.openapi()["paths"]["/openapi.json"].is_null());
}

#[tokio::test]
async fn the_plugin_serves_the_whole_document_when_asked() {
    let docs = zeste::docs::Docs::new()
        .full()
        .path("/api/docs/")
        .openapi("/api/schema")
        .scalar("/static/scalar.js");
    let Some((app, state)) = served(docs, "docs_full").await else {
        return;
    };
    let (status, _, body) = get(&app, &state, None, "/api/schema.json").await;
    assert_eq!(status, 200);
    assert_eq!(operations(&body).len(), 6);
    // No credentials are read: a wrong token is not refused.
    let (status, _, _) = get(&app, &state, Some("nobody"), "/api/schema/time.json").await;
    assert_eq!(status, 200);
    let (status, _, page) = get(&app, &state, None, "/api/docs").await;
    assert_eq!(status, 200);
    assert!(page.contains(r#"<script src="/static/scalar.js">"#));
    assert!(!page.contains("integrity"));
}

#[test]
fn the_environment_chooses() {
    use zeste::docs::{Docs, Serving};
    // SAFETY: the only test of this binary that reads these variables.
    unsafe {
        std::env::set_var("ZESTE_DOCS", "full");
    }
    assert_eq!(
        Docs::from_env().unwrap().filtered().serving(),
        Serving::Full
    );
    unsafe {
        std::env::set_var("ZESTE_DOCS", "");
    }
    assert_eq!(Docs::from_env().unwrap().serving(), Serving::Filtered);
    unsafe {
        std::env::set_var("ZESTE_DOCS", "all");
    }
    assert_eq!(
        Docs::from_env().unwrap_err(),
        "ZESTE_DOCS=all: zeste reads `filtered` (each user's document) or `full` (every \
         operation, to everyone)"
    );
    unsafe {
        std::env::remove_var("ZESTE_DOCS");
    }
}
