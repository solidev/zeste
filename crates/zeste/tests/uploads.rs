//! Uploads read as they come (`Uploads`, `Part`): a body larger than
//! `ZESTE_BODY_LIMIT` (1 MiB here) and under the action's own limit is
//! read part by part, never whole (its largest piece is the parser's,
//! not the body), saved to a file as it comes; past the action's limit, a
//! `413` and the partial file removed; an action its rules refuse is
//! answered before its body is read. Over axum and actix-web, and the
//! tests' client.
#![cfg(all(feature = "testing", feature = "axum", feature = "actix"))]

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use zeste::api::{Api, ApiError, Bytes, Uploads};
use zeste::testing::{Client, Multipart};
use zeste::{Application, View, actions};

/// What `count` read.
#[derive(Debug, serde::Serialize, serde::Deserialize, zeste::JsonSchema)]
pub struct Counted {
    /// Each part's name and size.
    pub parts: Vec<(String, u64)>,
    /// The largest piece a part's bytes came in.
    pub largest: usize,
}

#[derive(View)]
#[view(path = "scans")]
#[rule(anyone)]
pub struct Scans;

#[actions]
impl Scans {
    /// Reads every part, piece by piece.
    #[action(POST, path = "count", body_limit = "96 MiB", parts(*))]
    pub async fn count(mut uploads: Uploads) -> Result<Counted, ApiError> {
        let mut counted = Counted {
            parts: Vec::new(),
            largest: 0,
        };
        while let Some(mut part) = uploads.next().await? {
            let mut size = 0;
            while let Some(piece) = part.chunk().await? {
                counted.largest = counted.largest.max(piece.len());
                size += piece.len() as u64;
            }
            counted.parts.push((part.name().to_owned(), size));
        }
        Ok(counted)
    }

    /// Saves each file in the scratch folder, by its name.
    #[action(
        POST,
        path = "save",
        body_limit = "96 MiB",
        parts(scans = "files", note = "text")
    )]
    pub async fn save(mut uploads: Uploads) -> Result<Vec<(String, u64)>, ApiError> {
        let mut saved = Vec::new();
        while let Some(part) = uploads.next().await? {
            let Some(name) = part.safe_file_name() else {
                part.text().await?;
                continue;
            };
            let written = part.save_to(folder().join(&name)).await?;
            assert_eq!(written.sha1.len(), 40);
            saved.push((name, written.size));
        }
        Ok(saved)
    }
}

#[derive(View)]
#[view(path = "locked")]
#[rule(staff)]
pub struct Locked;

#[actions]
impl Locked {
    /// Never reached by an anonymous request.
    #[action(POST, path = "", body_limit = "96 MiB", parts(*))]
    pub async fn send(_uploads: Uploads) -> Result<u64, ApiError> {
        panic!("a refused request reached the action")
    }
}

/// Where `save` writes.
fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("uploads")
}

/// The global limit, 1 MiB, before any body is read.
fn app() -> Application {
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: set once, before any test of this binary reads it.
    ONCE.call_once(|| unsafe { std::env::set_var("ZESTE_BODY_LIMIT", "1048576") });
    assert_eq!(zeste::api::call::body_limit(), 1 << 20);
    Application::new("Uploads", "1").api(Api::new("scans").view::<Scans>().view::<Locked>())
}

const BOUNDARY: &str = "zeste-upload-boundary";

/// A form of one file part `scans`, its file `name`, of `size` bytes, generated
/// as it is sent: its pieces of 64 KiB, and the bytes read of it counted.
fn form(
    name: &str,
    size: usize,
    read: Arc<AtomicUsize>,
) -> impl futures_util::Stream<Item = Result<Bytes, std::io::Error>> + Send + 'static {
    let head = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"scans\"; filename=\"{name}\"\r\n\
         Content-Type: application/pdf\r\n\r\n"
    );
    let tail = format!("\r\n--{BOUNDARY}--\r\n");
    let pieces = size.div_ceil(64 << 10);
    let body = (0..pieces).map(move |i| {
        let n = (64 << 10).min(size - i * (64 << 10));
        Bytes::from(vec![b'x'; n])
    });
    let all = std::iter::once(Bytes::from(head))
        .chain(body)
        .chain(std::iter::once(Bytes::from(tail)));
    futures_util::stream::iter(all.map(move |piece| {
        read.fetch_add(piece.len(), Ordering::Relaxed);
        Ok(piece)
    }))
}

fn content_type() -> String {
    format!("multipart/form-data; boundary={BOUNDARY}")
}

/// No file nor part left in the folder under `name`.
fn left_behind(name: &str) -> Vec<String> {
    std::fs::read_dir(folder())
        .map(|entries| {
            entries
                .filter_map(|e| e.ok()?.file_name().into_string().ok())
                .filter(|n| n.contains(name))
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn axum_reads_an_upload_as_it_comes() {
    use axum::body::Body;
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let app = app();
    let Some(db) = zeste::testing::fresh_schema(&app, "uploads_axum").await else {
        return;
    };
    let router = app.router(app.state(db));
    let post = |path: &str, size: usize, read: Arc<AtomicUsize>| {
        axum::http::Request::post(path)
            .header("content-type", content_type())
            .body(Body::from_stream(form("axum.pdf", size, read)))
            .unwrap()
    };
    // 64 MiB, the global limit 1 MiB: read part by part.
    let read = Arc::new(AtomicUsize::new(0));
    let res = router
        .clone()
        .oneshot(post("/scans/count", 64 << 20, read.clone()))
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let counted: Counted = serde_json::from_slice(&body).unwrap();
    assert_eq!(counted.parts, [("scans".to_owned(), 64 << 20)]);
    assert!(
        counted.largest <= 1 << 20,
        "a piece of {} bytes",
        counted.largest
    );
    // Saved to a file as it comes.
    std::fs::remove_file(folder().join("axum.pdf")).ok();
    let res = router
        .clone()
        .oneshot(post("/scans/save", 64 << 20, Arc::default()))
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    let size = std::fs::metadata(folder().join("axum.pdf")).unwrap().len();
    assert_eq!(size, 64 << 20);
    std::fs::remove_file(folder().join("axum.pdf")).unwrap();
    // Past the action's limit: a 413, nothing left.
    let res = router
        .clone()
        .oneshot(post("/scans/save", 100 << 20, Arc::default()))
        .await
        .unwrap();
    assert_eq!(res.status(), 413);
    assert_eq!(left_behind("axum.pdf"), Vec::<String>::new());
    // Refused by its rules: answered, its body unread.
    let read = Arc::new(AtomicUsize::new(0));
    let res = router
        .clone()
        .oneshot(post("/locked", 8 << 20, read.clone()))
        .await
        .unwrap();
    assert_eq!(res.status(), 401);
    assert_eq!(read.load(Ordering::Relaxed), 0);
}

#[actix_web::test]
async fn actix_reads_an_upload_as_it_comes() {
    use actix_web::{App, test, web};
    let app = app();
    let Some(db) = zeste::testing::fresh_schema(&app, "uploads_actix").await else {
        return;
    };
    let state = app.state(db);
    let service = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(|cfg| app.configure(cfg)),
    )
    .await;
    let post = |path: &str, size: usize| {
        test::TestRequest::post()
            .uri(path)
            .insert_header(("content-type", content_type()))
            .set_payload(whole("actix.pdf", size))
            .to_request()
    };
    let res = test::call_service(&service, post("/scans/count", 8 << 20)).await;
    assert_eq!(res.status().as_u16(), 200);
    let counted: Counted = test::read_body_json(res).await;
    // Past the global limit; actix-web's test request holds its body in
    // one piece (axum's test above sends it in pieces of 64 KiB).
    assert_eq!(counted.parts, [("scans".to_owned(), 8 << 20)]);
    let res = test::call_service(&service, post("/scans/save", 100 << 20)).await;
    assert_eq!(res.status().as_u16(), 413);
    assert_eq!(left_behind("actix.pdf"), Vec::<String>::new());
    let res = test::call_service(&service, post("/locked", 2 << 20)).await;
    assert_eq!(res.status().as_u16(), 401);
}

/// The form of [`form`], whole: what a test request of actix-web holds.
fn whole(name: &str, size: usize) -> Vec<u8> {
    let head = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"scans\"; filename=\"{name}\"\r\n\
         Content-Type: application/pdf\r\n\r\n"
    );
    let mut body = head.into_bytes();
    body.resize(body.len() + size, b'x');
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    body
}

#[tokio::test]
async fn the_client_gives_an_upload_whole() {
    let app = app();
    let Some(db) = zeste::testing::fresh_schema(&app, "uploads_client").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let form = Multipart::new()
        .text("note", "two scans")
        .file("scans", "a.pdf", "application/pdf", vec![b'a'; 3 << 20])
        .file("scans", "../b.pdf", "application/pdf", vec![b'b'; 10]);
    let saved = client.post("/scans/save").multipart(form).await;
    saved.assert_status(200);
    assert_eq!(
        saved.json(),
        serde_json::json!([["a.pdf", 3 << 20], ["b.pdf", 10]])
    );
    // A body that is not a form: a 400.
    let refused = client
        .post("/scans/save")
        .body("application/json", "{}")
        .unchecked()
        .await;
    refused.assert_status(400);
    // Past the action's limit, whole: a 413 before anything.
    let large = Multipart::new().file("scans", "c.pdf", "application/pdf", vec![0; 97 << 20]);
    let refused = client
        .post("/scans/save")
        .multipart(large)
        .unchecked()
        .await;
    refused.assert_status(413);
}

#[test]
fn the_document_says_the_forms() {
    let document = app().openapi();
    let any = &document["paths"]["/scans/count"]["post"]["requestBody"];
    assert_eq!(any["required"], true);
    let schema = &any["content"]["multipart/form-data"]["schema"];
    assert_eq!(schema["additionalProperties"]["format"], "binary");
    let named = &document["paths"]["/scans/save"]["post"]["requestBody"]["content"];
    let parts = &named["multipart/form-data"]["schema"]["properties"];
    assert_eq!(parts["scans"]["items"]["format"], "binary");
    assert_eq!(parts["note"]["type"], "string");
}
