//! Files answered by actions (`Result<Download, ApiError>`): a
//! reservation's ticket, made as it is sent, and its scans, stored files
//! answered with their ranges, `ETag`, `304`s and `HEAD`; another user's
//! reservation a 404 before the storage is read; the OpenAPI document's
//! file answers; `zeste check` when the application has no storage. Scans
//! uploaded as they come (`Uploads`, `Part::save`), through the client,
//! axum and actix-web; another user's refused before its body is read.
//!
//! In a folder of the target's scratch space, through the tests' client.

use serde_json::Value;
use zeste::testing::{Client, Multipart, Test};

/// Alice's reservation (R0001), and Bob's (R0003).
const ALICES: &str = "00000000-0000-7000-8000-000000000201";
const BOBS: &str = "00000000-0000-7000-8000-000000000203";

/// The railway with its storage in a folder of its own, and a client.
fn with_storage(t: &Test, name: &str) -> (zeste::storage::Storage, Client) {
    let folder = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::remove_dir_all(&folder).ok();
    let storage = zeste::storage::Storage::local(&folder).unwrap();
    let app = sample::bare_app().with(storage);
    let state = app.state(t.db.clone());
    let storage = state
        .services
        .get::<zeste::storage::Storage>()
        .unwrap()
        .clone();
    (storage, Client::with_state(&app, state))
}

#[zeste::test(seed = "../seed.sql")]
async fn a_ticket_is_made_as_it_is_sent(t: Test) {
    let (_, client) = with_storage(&t, "files-ticket");
    let alice = client.token("alice-token");
    let ticket = alice.get(&format!("/reservations/{ALICES}/ticket")).await;
    ticket.assert_status(200);
    assert!(ticket.is_streamed());
    assert_eq!(ticket.chunks().len(), 4);
    assert!(
        ticket.text().contains("Reservation R0001"),
        "{}",
        ticket.text()
    );
    assert_eq!(
        ticket.header("content-disposition"),
        Some("attachment; filename=\"ticket-R0001.txt\"")
    );
    assert_eq!(
        ticket.header("content-type"),
        Some("text/plain; charset=utf-8")
    );
    // The action's own header; no cache said, none sent.
    assert_eq!(ticket.header("x-robots-tag"), Some("noindex"));
    assert_eq!(ticket.header("cache-control"), None);
    // Bob's reservation is not in Alice's mode: a 404, as its retrieve.
    let other = alice.get(&format!("/reservations/{BOBS}/ticket")).await;
    other.assert_status(404);
    client
        .get(&format!("/reservations/{ALICES}/ticket"))
        .await
        .assert_status(401);
}

#[zeste::test(seed = "../seed.sql")]
async fn a_scan_is_a_stored_file(t: Test) {
    let (storage, client) = with_storage(&t, "files-scan");
    let pdf = b"%PDF-1.4 a scanned form".to_vec();
    let key = format!("reservations/{ALICES}/scans/form.pdf");
    storage.put(&key, &pdf).await.unwrap();
    let alice = client.token("alice-token");
    let path = format!("/reservations/{ALICES}/scans/form.pdf");

    let whole = alice.get(&path).await;
    whole.assert_status(200);
    assert_eq!(whole.bytes(), pdf.as_slice());
    assert_eq!(whole.header("content-type"), Some("application/pdf"));
    assert_eq!(
        whole.header("content-disposition"),
        Some("inline; filename=\"form.pdf\"")
    );
    let etag = whole.header("etag").unwrap().to_owned();
    // A range, the client's copy current, a HEAD.
    let range = alice.get(&path).header("range", "bytes=0-3").await;
    range.assert_status(206);
    assert_eq!(range.bytes(), b"%PDF");
    let current = alice.get(&path).header("if-none-match", &etag).await;
    current.assert_status(304);
    assert!(current.bytes().is_empty());
    // Kept an hour by Alice's browser alone, its 206 and 304 too.
    for answer in [&whole, &range, &current] {
        assert_eq!(
            answer.header("cache-control"),
            Some("private, max-age=3600")
        );
    }
    let head = alice.head(&path).await;
    head.assert_status(200);
    assert!(head.bytes().is_empty());
    assert_eq!(
        head.header("content-length"),
        Some(pdf.len().to_string().as_str())
    );
    // Not stored, or a name out of the folder: a 404.
    alice
        .get(&format!("/reservations/{ALICES}/scans/other.pdf"))
        .await
        .assert_status(404);
    alice
        .get(&format!("/reservations/{ALICES}/scans/..form.pdf"))
        .await
        .assert_status(404);
    // Bob's scan, asked by Alice: a 404 before the storage is read.
    storage
        .put(&format!("reservations/{BOBS}/scans/form.pdf"), &pdf)
        .await
        .unwrap();
    alice
        .get(&format!("/reservations/{BOBS}/scans/form.pdf"))
        .await
        .assert_status(404);
}

#[zeste::test(seed = "../seed.sql")]
async fn the_document_says_the_files(t: Test) {
    let document: Value = t.app.openapi();
    let ticket = &document["paths"]["/reservations/{id}/ticket"]["get"]["responses"];
    let schema = &ticket["200"]["content"]["text/plain"]["schema"];
    assert_eq!(schema["type"], "string");
    assert_eq!(schema["contentMediaType"], "text/plain");
    assert_eq!(schema["format"], "binary");
    let scan = &document["paths"]["/reservations/{id}/scans/{name}"]["get"]["responses"];
    for status in ["200", "206", "304", "416", "404"] {
        assert!(scan.get(status).is_some(), "{status}: {scan}");
    }
    assert!(scan["206"]["content"]["application/pdf"].is_object());
    assert!(!document.to_string().contains("x-zeste-file"));
    // The scans' form: its parts, files as binary.
    let scans = &document["paths"]["/reservations/{id}/scans"]["post"]["requestBody"];
    let form = &scans["content"]["multipart/form-data"]["schema"];
    assert_eq!(form["properties"]["scans"]["type"], "array");
    assert_eq!(form["properties"]["scans"]["items"]["format"], "binary");
    assert!(scans["content"].get("application/json").is_none());
    // A station's input has a file: a form beside its JSON.
    let station = &document["paths"]["/stations"]["post"]["requestBody"]["content"];
    assert!(station["application/json"].is_object());
    let photo = &station["multipart/form-data"]["schema"]["properties"]["photo"];
    assert_eq!(photo["contentMediaType"], "application/octet-stream");
    let name = &station["multipart/form-data"]["schema"]["properties"]["name"];
    assert_eq!(name["type"], "string");
}

#[test]
fn check_wants_a_storage_for_stored_files() {
    let problems = zeste::testing::problems(&sample::bare_app());
    assert!(
        problems.iter().any(|p| p
            == "/reservations: the action `scan` answers a stored file (`Download::stored`), \
                and the application has no storage: install one \
                (`.with(zeste::storage::Storage::from_env()?)`, zeste's feature `storage`)"),
        "{problems:#?}"
    );
    // The ticket is streamed: it needs none.
    assert!(!problems.iter().any(|p| p.contains("`ticket`")));
    let app = sample::bare_app()
        .with(zeste::storage::Storage::local(env!("CARGO_TARGET_TMPDIR")).unwrap());
    assert!(app.file_problems().is_empty());
}

#[zeste::test(seed = "../seed.sql")]
async fn scans_are_stored_as_they_come(t: Test) {
    let (storage, client) = with_storage(&t, "files-scans");
    let alice = client.token("alice-token");
    let form = Multipart::new()
        .file(
            "scans",
            "form.pdf",
            "application/pdf",
            b"%PDF-1.4 form".to_vec(),
        )
        .file(
            "scans",
            "../voucher.pdf",
            "application/pdf",
            b"%PDF-1.4 voucher".to_vec(),
        );
    let sent = alice
        .post(&format!("/reservations/{ALICES}/scans"))
        .multipart(form)
        .await;
    sent.assert_status(200);
    assert_eq!(sent.json(), serde_json::json!(["form.pdf", "voucher.pdf"]));
    let got = alice
        .get(&format!("/reservations/{ALICES}/scans/voucher.pdf"))
        .await;
    assert_eq!(got.bytes(), b"%PDF-1.4 voucher");
    // Bob's reservation, in Alice's mode: a 404, nothing stored.
    let form = Multipart::new().file("scans", "x.pdf", "application/pdf", b"x".to_vec());
    alice
        .post(&format!("/reservations/{BOBS}/scans"))
        .multipart(form)
        .await
        .assert_status(404);
    let bobs = storage
        .keys(Some(&format!("reservations/{BOBS}")))
        .await
        .unwrap();
    assert!(bobs.is_empty(), "{bobs:?}");
}

#[cfg(any(feature = "axum", feature = "actix"))]
const BOUNDARY: &str = "sample-scans";

#[cfg(feature = "axum")]
/// A form of one scan `name` of `size` bytes, made as it is sent in
/// pieces of 64 KiB; the bytes read of it counted in `read`.
fn generated(
    name: &str,
    size: usize,
    read: std::sync::Arc<std::sync::atomic::AtomicUsize>,
) -> impl futures_util::Stream<Item = Result<zeste::api::Bytes, std::io::Error>> + Send + 'static {
    use zeste::api::Bytes;
    let head = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"scans\"; filename=\"{name}\"\r\n\r\n"
    );
    let tail = format!("\r\n--{BOUNDARY}--\r\n");
    let body = (0..size.div_ceil(64 << 10))
        .map(move |i| Bytes::from(vec![b's'; (64 << 10).min(size - i * (64 << 10))]));
    let all = std::iter::once(Bytes::from(head))
        .chain(body)
        .chain(std::iter::once(Bytes::from(tail)));
    futures_util::stream::iter(all.map(move |piece| {
        read.fetch_add(piece.len(), std::sync::atomic::Ordering::Relaxed);
        Ok(piece)
    }))
}

#[cfg(feature = "axum")]
#[zeste::test(seed = "../seed.sql")]
async fn axum_stores_a_scan_as_it_comes(t: Test) {
    use axum::body::Body;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tower::ServiceExt;
    let folder = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("files-axum");
    std::fs::remove_dir_all(&folder).ok();
    let app = sample::bare_app().with(zeste::storage::Storage::local(&folder).unwrap());
    let router = app.router(app.state(t.db.clone()));
    let sized = |id: &str, name: &str, size: usize, read: Arc<AtomicUsize>| {
        axum::http::Request::post(format!("/reservations/{id}/scans"))
            .header("authorization", "Bearer alice-token")
            .header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(Body::from_stream(generated(name, size, read)))
            .unwrap()
    };
    let post = |id: &str, read: Arc<AtomicUsize>| sized(id, "big.pdf", 40 << 20, read);
    // 40 MiB, past ZESTE_BODY_LIMIT (32 MiB), under the action's 256.
    let res = router
        .clone()
        .oneshot(post(ALICES, Arc::default()))
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    let key = format!("reservations/{ALICES}/scans/big.pdf");
    assert_eq!(std::fs::metadata(folder.join(key)).unwrap().len(), 40 << 20);
    // Bob's: a 404, none of its body read.
    let read = Arc::new(AtomicUsize::new(0));
    let res = router
        .clone()
        .oneshot(post(BOBS, read.clone()))
        .await
        .unwrap();
    assert_eq!(res.status(), 404);
    assert_eq!(read.load(Ordering::Relaxed), 0);
    // Past the action's 256 MiB: a 413, nothing left in the storage.
    let res = router
        .clone()
        .oneshot(sized(ALICES, "huge.pdf", 257 << 20, Arc::default()))
        .await
        .unwrap();
    assert_eq!(res.status(), 413);
    let scans = folder.join(format!("reservations/{ALICES}/scans"));
    let left: Vec<String> = std::fs::read_dir(scans)
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .collect();
    assert_eq!(left, ["big.pdf"]);
}

#[cfg(feature = "actix")]
#[zeste::test(seed = "../seed.sql")]
async fn actix_stores_a_scan_as_it_comes(t: Test) {
    use actix_web::{App, test, web};
    let folder = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("files-actix");
    std::fs::remove_dir_all(&folder).ok();
    let app = sample::bare_app().with(zeste::storage::Storage::local(&folder).unwrap());
    let state = app.state(t.db.clone());
    // actix-web's test server runs on its own runtime, on this thread.
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async move {
            let service = test::init_service(
                App::new()
                    .app_data(web::Data::new(state))
                    .configure(|cfg| app.configure(cfg)),
            )
            .await;
            let mut body = format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"scans\"; filename=\"big.pdf\"\r\n\r\n"
            )
            .into_bytes();
            body.resize(body.len() + (33 << 20), b's');
            body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
            let request = test::TestRequest::post()
                .uri(&format!("/reservations/{ALICES}/scans"))
                .insert_header(("authorization", "Bearer alice-token"))
                .insert_header(("content-type", format!("multipart/form-data; boundary={BOUNDARY}")))
                .set_payload(body)
                .to_request();
            let res = test::call_service(&service, request).await;
            assert_eq!(res.status().as_u16(), 200);
        })
        .await;
    let key = format!("reservations/{ALICES}/scans/big.pdf");
    assert_eq!(std::fs::metadata(folder.join(key)).unwrap().len(), 33 << 20);
}
