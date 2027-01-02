//! Routes an application writes with its web framework's own types, in its
//! tests: the client serves axum's, held to the document when it describes
//! them, and `ClientAddress` gives a handler the client's address. On
//! PostgreSQL (the application's state wants a database).
#![cfg(all(feature = "testing", feature = "axum", feature = "actix"))]

use std::net::SocketAddr;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use serde_json::json;
use zeste::Application;
use zeste::api::{Answer, Api, AppState, ClientAddress, Plugin, Proxy, Route, Setup};
use zeste::testing::Client;

// ANCHOR: address
async fn who(ClientAddress(address): ClientAddress) -> String {
    address.map_or("unknown".to_owned(), |ip| ip.to_string())
}
// ANCHOR_END: address

/// What the document says is an object with an `id`.
async fn link(Path(id): Path<String>) -> (StatusCode, axum::Json<serde_json::Value>) {
    match id.as_str() {
        "wrong" => (StatusCode::OK, axum::Json(json!({ "id": "text" }))),
        "gone" => (StatusCode::GONE, axum::Json(json!({}))),
        _ => (StatusCode::OK, axum::Json(json!({ "id": 3 }))),
    }
}

async fn echo(State(_): State<AppState>, body: String) -> String {
    body
}

fn own() -> axum::Router<AppState> {
    axum::Router::new()
        .route("/who", get(who))
        .route("/links/{id}", get(link))
        .route("/known", post(echo))
        .route("/boom", get(async || -> &'static str { panic!("a bug") }))
        .route("/pieces", get(pieces))
}

async fn pieces() -> axum::body::Body {
    let pieces = ["one ", "two"].map(Ok::<_, std::io::Error>);
    axum::body::Body::from_stream(futures_util::stream::iter(pieces))
}

struct Known;

impl Plugin for Known {
    fn install(self, setup: &mut Setup<'_>) {
        setup.route(Route::get("/known", |_| async {
            let mut answer = Answer::new(200);
            answer.body = b"zeste's".to_vec();
            answer
        }));
    }
}

fn app() -> Application {
    let described = json!({ "responses": { "200": { "description": "a link", "content": {
        "application/json": { "schema": {
            "type": "object", "properties": { "id": { "type": "integer" } } } } } } } });
    let api = Api::new("links")
        .axum(own)
        .actix(|cfg| {
            cfg.route("/who", actix_web::web::get().to(who));
        })
        .describe(move |document| document.path("/links/{id}", "get", described.clone()));
    Application::new("Own", "1")
        .api(api)
        .with(Known)
        .trusted_proxies(["10.0.0.0/8".parse::<Proxy>().unwrap()])
}

async fn client(schema: &str) -> Option<Client> {
    let app = app();
    let db = zeste::testing::fresh_schema(&app, schema).await?;
    Some(Client::new(&app, &db))
}

fn peer(text: &str) -> SocketAddr {
    text.parse().unwrap()
}

#[tokio::test]
async fn the_client_serves_the_routes_of_axum() {
    let Some(client) = client("own_routes_client").await else {
        return;
    };
    assert_eq!(client.get("/links/3").await.json(), json!({ "id": 3 }));
    // One path, zeste's GET and axum's POST: as on a server.
    assert_eq!(client.get("/known").await.text(), "zeste's");
    let echoed = client.post("/known").body("text/plain", "sent").await;
    assert_eq!(echoed.text(), "sent");
    client.put("/known").await.assert_status(405);
    client.get("/nothing").await.assert_status(404);
    client.get("/boom").unchecked().await.assert_status(500);

    let head = client.head("/who").await;
    assert_eq!((head.status(), head.text()), (200, String::new()));
    assert_eq!(head.header("content-length"), Some("7"));
    let streamed = client.get("/pieces").await;
    assert_eq!(streamed.chunks(), [&b"one "[..], b"two"]);
    // Not a URL: said, and no panic.
    let wrong = client.get("/links/a b").unchecked().await;
    assert_eq!(wrong.status(), 400);
    assert!(
        wrong.text().contains("is not a request"),
        "{}",
        wrong.text()
    );
}

#[tokio::test]
async fn an_answer_is_held_to_what_the_document_describes() {
    let Some(client) = client("own_routes_document").await else {
        return;
    };
    for path in ["/links/wrong", "/links/gone"] {
        client.get(path).unchecked().await;
        let request = client.get(path).send();
        let refused = tokio::spawn(request).await.unwrap_err().into_panic();
        let said = refused.downcast_ref::<String>().unwrap();
        assert!(said.contains("not as the OpenAPI document says"), "{said}");
    }
}

#[tokio::test]
async fn a_handler_has_the_clients_address() {
    let Some(client) = client("own_routes_address").await else {
        return;
    };
    let forwarded = "198.51.100.7";
    let who = async |from: &str| {
        let request = client.get("/who").header("x-forwarded-for", forwarded);
        request.peer(peer(from)).await.text()
    };
    assert_eq!(client.get("/who").await.text(), "unknown");
    assert_eq!(who("203.0.113.9:4000").await, "203.0.113.9");
    assert_eq!(who("10.0.0.5:4000").await, forwarded);
    assert_eq!(who("[::ffff:10.0.0.5]:4000").await, forwarded);

    // The same handler, with actix-web.
    use actix_web::{App, test, web};
    let app = app();
    let state = web::Data::new(client.state().clone());
    let server = App::new()
        .app_data(state)
        .configure(|cfg| app.configure(cfg));
    let server = test::init_service(server).await;
    for (from, expected) in [
        ("203.0.113.9:4000", "203.0.113.9"),
        ("10.0.0.5:4000", forwarded),
    ] {
        let request = test::TestRequest::get()
            .uri("/who")
            .peer_addr(peer(from))
            .insert_header(("x-forwarded-for", forwarded));
        let body = test::call_and_read_body(&server, request.to_request()).await;
        assert_eq!(body, expected.as_bytes());
    }
}
