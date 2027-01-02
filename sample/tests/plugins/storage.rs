//! The storage: files in a folder and in S3, a file made then downloaded,
//! a private folder.

use super::*;

/// A station's photo: sent in JSON and in a form, stored, answered with its
/// URL, served, removed.
async fn photos(app: zeste::Application, db: zeste::prelude::Db) -> zeste::storage::Storage {
    use base64::Engine;

    let state = app.state(db);
    let png: &[u8] = b"\x89PNG\r\n\x1a\nnot really an image";
    let content = base64::engine::general_purpose::STANDARD.encode(png);
    let (status, _, body) = send(
        &app, &state, "PATCH", "/stations/1",
        Some(serde_json::json!({ "photo": { "name": "../Gare de Lyon.png", "type": "image/png", "content": content } })),
    )
    .await;
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(status, 200, "{body}");
    let photo = &body["photo"];
    assert_eq!(photo["name"], "Gare_de_Lyon.png");
    assert_eq!(photo["size"], png.len());
    let url = photo["url"].as_str().unwrap().to_owned();
    // In a list too, the size asked of the storage once.
    let (_, _, list) = send(
        &app,
        &state,
        "GET",
        "/stations?ordering=id&page_size=1",
        None,
    )
    .await;
    let list: Value = serde_json::from_slice(&list).unwrap();
    assert_eq!(list["results"][0]["photo"]["url"], url.as_str());

    // A form: text values for fields that are not text, a file.
    let (status, body) = send_form(
        &app,
        &state,
        "/stations/2",
        form(
            &[("platforms", "7"), ("opened", "")],
            &[("photo", "plan.pdf", "application/pdf", b"%PDF-1.4")],
        ),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["platforms"], 7);
    assert_eq!(body["opened"], Value::Null);
    assert_eq!(body["photo"]["name"], "plan.pdf");
    assert_eq!(body["photo"]["size"], 8);
    // A wrong value in a form is an error of its field.
    let (status, body) = send_form(
        &app,
        &state,
        "/stations/2",
        form(&[("platforms", "many")], &[]),
    )
    .await;
    assert_eq!(status, 400);
    assert!(body.get("platforms").is_some(), "{body}");

    // Null removes it.
    let (_, _, body) = send(
        &app,
        &state,
        "PATCH",
        "/stations/2",
        Some(serde_json::json!({ "photo": null })),
    )
    .await;
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(body["photo"], Value::Null);

    state
        .services
        .get::<zeste::storage::Storage>()
        .unwrap()
        .clone()
}

/// The body of a download, streamed: read whole.
async fn body_of(answer: &zeste::api::Answer) -> Vec<u8> {
    match &answer.stream {
        Some(stream) => stream.read().await.pieces.concat(),
        None => answer.body.clone(),
    }
}

/// `key` downloaded for requests with these headers.
async fn asked(
    storage: &zeste::storage::Storage,
    key: &str,
    headers: &[(&str, &str)],
) -> (zeste::api::Answer, Vec<u8>) {
    let request = zeste::api::Request {
        method: "GET".to_owned(),
        headers: headers
            .iter()
            .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
            .collect(),
        ..zeste::api::Request::default()
    };
    let answer = storage.download_for(&request, key, "f.png", false).await;
    let body = body_of(&answer).await;
    (answer, body)
}

/// A stored file's ranges, `ETag` and `304`s, as `download_for` answers
/// them (the served path too, which answers the same).
async fn ranges_of(storage: &zeste::storage::Storage, key: &str) {
    let whole = storage.get(key).await.unwrap().unwrap();
    let size = whole.len();
    let (answer, body) = asked(storage, key, &[]).await;
    assert!(answer.is_streamed());
    assert_eq!((answer.status, body.as_slice()), (200, whole.as_slice()));
    assert_eq!(answer.header("accept-ranges"), Some("bytes"));
    assert_eq!(
        answer.header("content-length"),
        Some(size.to_string().as_str())
    );
    let etag = answer.header("etag").unwrap().to_owned();
    // The key's hash: what an upload's key holds.
    let hash: String = key
        .rsplit('/')
        .skip(1)
        .take(2)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    assert_eq!(etag, format!("\"{hash}\""));
    let modified = answer.header("last-modified").unwrap().to_owned();

    let (answer, body) = asked(storage, key, &[("range", "bytes=0-3")]).await;
    assert_eq!((answer.status, body.as_slice()), (206, &whole[..4]));
    assert_eq!(
        answer.header("content-range"),
        Some(format!("bytes 0-3/{size}").as_str())
    );
    assert_eq!(answer.header("content-length"), Some("4"));
    let (answer, body) = asked(storage, key, &[("range", "bytes=-5")]).await;
    assert_eq!((answer.status, body.as_slice()), (206, &whole[size - 5..]));
    let outside = format!("bytes={size}-");
    let (answer, _) = asked(storage, key, &[("range", &outside)]).await;
    assert_eq!(answer.status, 416);
    assert_eq!(
        answer.header("content-range"),
        Some(format!("bytes */{size}").as_str())
    );
    // Several ranges: the whole file.
    let (answer, body) = asked(storage, key, &[("range", "bytes=0-1,4-5")]).await;
    assert_eq!((answer.status, body.len()), (200, size));
    // The client's copy is current: nothing sent.
    let (answer, body) = asked(storage, key, &[("if-none-match", &etag)]).await;
    assert_eq!((answer.status, body.len()), (304, 0));
    let (answer, _) = asked(storage, key, &[("if-modified-since", &modified)]).await;
    assert_eq!(answer.status, 304);
    let (answer, _) = asked(storage, key, &[("if-none-match", "\"other\"")]).await;
    assert_eq!(answer.status, 200);
}

/// Files stored as they come (`put_stream`): whole, their size and SHA-1
/// (the hash an upload's key holds); cut short, nothing left.
async fn streamed_in(storage: &zeste::storage::Storage) {
    use zeste::api::Bytes;
    let piece = vec![b'p'; 2 << 20];
    let pieces: Vec<Result<Bytes, std::io::Error>> =
        (0..3).map(|_| Ok(Bytes::from(piece.clone()))).collect();
    let saved = storage
        .put_stream(
            "streams/whole.bin",
            Box::pin(futures_util::stream::iter(pieces)),
        )
        .await
        .unwrap();
    assert_eq!(saved.size, 6 << 20);
    let whole = piece.repeat(3);
    let stored = storage
        .store(None, "same.bin", whole.clone())
        .await
        .unwrap();
    let hash: String = stored.0.split('/').take(2).collect();
    assert_eq!(saved.sha1, hash);
    assert_eq!(
        storage.get("streams/whole.bin").await.unwrap().unwrap(),
        whole
    );
    // An error of the pieces: nothing stored under the key.
    let cut = vec![
        Ok(Bytes::from(piece.clone())),
        Err(std::io::Error::other("the client went")),
    ];
    let refused = storage
        .put_stream("streams/cut.bin", Box::pin(futures_util::stream::iter(cut)))
        .await;
    assert!(refused.is_err());
    assert_eq!(storage.get("streams/cut.bin").await.unwrap(), None);
    let keys = storage.keys(Some("streams")).await.unwrap();
    assert_eq!(keys, ["streams/whole.bin"]);
    storage.delete("streams/whole.bin").await.unwrap();
    storage.delete(&stored.0).await.unwrap();
}

#[zeste::test(seed = "../../seed.sql")]
async fn files_in_a_folder(t: Test) {
    let db = t.db.clone();
    let folder = std::env::temp_dir().join(format!("zeste-media-{}", std::process::id()));
    let storage = zeste::storage::Storage::local(&folder)
        .unwrap()
        .serve("/media");
    let app = sample::bare_app().with(storage);
    let storage = photos(app.clone(), db.clone()).await;
    // The files are in the folder, under their keys, served by the
    // application.
    let keys = storage.keys(None).await.unwrap();
    assert_eq!(keys.len(), 2, "{keys:?}");
    let photo = keys
        .iter()
        .find(|k| k.ends_with("Gare_de_Lyon.png"))
        .unwrap();
    assert!(folder.join(photo).exists());
    let state = app.state(db);
    let (status, headers, body) = send(&app, &state, "GET", &format!("/media/{photo}"), None).await;
    assert_eq!(status, 200);
    assert_eq!(header(&headers, "content-type"), Some("image/png"));
    assert!(body.starts_with(b"\x89PNG"));
    let (status, _, _) = send(&app, &state, "GET", "/media/ab/nothing.png", None).await;
    assert_eq!(status, 404);
    ranges_of(&storage, photo).await;
    streamed_in(&storage).await;
    // The served path: a range, kept a year.
    let (status, headers, body) = request(
        &app,
        &state,
        None,
        "GET",
        &format!("/media/{photo}"),
        None,
        &[("range", "bytes=0-3")],
    )
    .await;
    assert_eq!((status, body.as_slice()), (206, b"\x89PNG".as_slice()));
    assert!(
        header(&headers, "cache-control")
            .unwrap()
            .contains("immutable")
    );
    std::fs::remove_dir_all(folder).ok();
}

/// The same in S3, when ZESTE_TEST_S3_URL names a server and its bucket
/// `zeste-test` exists (`make s3-bucket`: RustFS, in docker-compose.yml).
#[zeste::test(seed = "../../seed.sql")]
async fn files_in_s3(t: Test) {
    let Ok(endpoint) = std::env::var("ZESTE_TEST_S3_URL") else {
        return;
    };
    let db = t.db.clone();
    s3_variables(&endpoint);
    let prefix = format!("run-{}", std::process::id());
    let storage = zeste::storage::Storage::s3("zeste-test", &prefix).unwrap();
    let app = sample::bare_app().with(storage);
    let state = app.state(db.clone());
    let storage = photos(app.clone(), db).await;
    let keys = storage.keys(None).await.unwrap();
    assert_eq!(keys.len(), 2, "{keys:?}");
    let photo = keys
        .iter()
        .find(|k| k.ends_with("Gare_de_Lyon.png"))
        .unwrap()
        .clone();
    assert!(
        storage
            .get(&photo)
            .await
            .unwrap()
            .unwrap()
            .starts_with(b"\x89PNG")
    );
    ranges_of(&storage, &photo).await;
    streamed_in(&storage).await;
    // A private bucket: the answer gives a signed address.
    let (_, _, body) = send(&app, &state, "GET", "/stations/1", None).await;
    let body: Value = serde_json::from_slice(&body).unwrap();
    let url = body["photo"]["url"].as_str().unwrap();
    assert!(
        url.starts_with(&endpoint) && url.contains("X-Amz-Signature"),
        "{url}"
    );
    for key in keys {
        storage.delete(&key).await.unwrap();
    }
}

/// A new bucket is made once; run again, it is found.
#[tokio::test]
async fn a_bucket_made() {
    let Ok(endpoint) = std::env::var("ZESTE_TEST_S3_URL") else {
        return;
    };
    s3_variables(&endpoint);
    let name = format!("zeste-init-{}", std::process::id());
    let storage = zeste::storage::Storage::s3(&name, "files").unwrap();
    assert!(storage.put("a.txt", b"a").await.is_err());
    use zeste::storage::Place;
    assert_eq!(storage.init().await, Ok(Place::BucketMade(name.clone())));
    assert_eq!(storage.init().await, Ok(Place::Bucket(name.clone())));
    storage.put("a.txt", b"a").await.unwrap();
    assert_eq!(storage.init().await, Ok(Place::Bucket(name)));
    storage.delete("a.txt").await.unwrap();

    // A name S3 refuses: the server's reason, not "there already".
    let refused = zeste::storage::Storage::s3("No_Such!Name", "").unwrap();
    let refused = refused.init().await.unwrap_err();
    assert!(
        refused.starts_with("making the bucket `No_Such!Name`: the server answered 4"),
        "{refused}"
    );
}

/// The variables of the test server.
fn s3_variables(endpoint: &str) {
    // SAFETY: the same values in every test that sets them, before the
    // store reads them.
    unsafe {
        std::env::set_var("AWS_ENDPOINT", endpoint);
        std::env::set_var("AWS_ALLOW_HTTP", "true");
        std::env::set_var("AWS_ACCESS_KEY_ID", "zeste");
        std::env::set_var("AWS_SECRET_ACCESS_KEY", "zestezeste");
        std::env::set_var("AWS_REGION", "us-east-1");
    }
}

/// `Storage::store` keeps a file an action made; `Storage::download`
/// answers it, read by the application or handed to nginx.
#[tokio::test]
async fn a_file_made_and_downloaded() {
    let folder = std::env::temp_dir().join(format!("zeste-download-{}", std::process::id()));
    let storage = zeste::storage::Storage::local(&folder).unwrap();
    let file = storage
        .store(Some("made"), "distances \"2026\".xlsx", b"PK...".to_vec())
        .await
        .unwrap();
    assert!(
        file.0.starts_with("made/") && file.0.ends_with(".xlsx"),
        "{}",
        file.0
    );

    let answer = storage
        .download(&file.0, "distances \"2026\".xlsx", true)
        .await;
    // Streamed: never held whole.
    assert!(answer.is_streamed());
    assert_eq!(
        (answer.status, body_of(&answer).await.as_slice()),
        (200, b"PK...".as_slice())
    );
    assert_eq!(
        answer.header("content-disposition"),
        Some("attachment; filename=\"distances \\\"2026\\\".xlsx\"")
    );
    assert_eq!(
        answer.header("content-type"),
        Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")
    );
    assert_eq!(
        storage
            .download("made/nothing.pdf", "nothing.pdf", false)
            .await
            .status,
        404
    );

    // Behind nginx: the application only says where the file is.
    let accel = zeste::storage::Storage::local(&folder)
        .unwrap()
        .accel_redirect("protected");
    let answer = accel.download(&file.0, "d.xlsx", false).await;
    assert_eq!(
        answer.header("x-accel-redirect").map(str::to_owned),
        Some(format!("/protected/{}", file.0))
    );
    assert_eq!(
        answer.header("content-disposition"),
        Some("inline; filename=\"d.xlsx\"")
    );
    assert!(answer.body.is_empty());
    let _ = std::fs::remove_dir_all(&folder);
}

/// A private folder: `/media` does not serve it, an answer gives it no
/// address; the other files are served as before.
#[zeste::test(seed = "../../seed.sql")]
async fn a_private_folder(t: Test) {
    use zeste::api::files::Files;

    let db = t.db.clone();
    let folder = std::env::temp_dir().join(format!("zeste-private-{}", std::process::id()));
    let storage = zeste::storage::Storage::local(&folder)
        .unwrap()
        .serve("/media")
        .private("made");
    let private = storage
        .store(Some("made"), "bill.pdf", b"%PDF".to_vec())
        .await
        .unwrap();
    let public = storage
        .store(Some("shown"), "map.png", b"PNG".to_vec())
        .await
        .unwrap();
    assert!(storage.is_private(&private.0) && !storage.is_private(&public.0));
    assert!(!storage.is_private("madeup/x.png"));

    let app = sample::bare_app().with(storage.clone());
    let state = app.state(db);
    let (status, _, _) = send(&app, &state, "GET", &format!("/media/{}", private.0), None).await;
    assert_eq!(status, 404);
    let (status, _, body) = send(&app, &state, "GET", &format!("/media/{}", public.0), None).await;
    assert_eq!((status, body.as_slice()), (200, b"PNG".as_slice()));

    // No address in an answer; the route that checks answers it.
    assert_eq!(storage.describe(&private.0).map(|d| d.0), Some(None));
    assert_eq!(
        storage.describe(&public.0).and_then(|d| d.0),
        Some(format!("/media/{}", public.0))
    );
    assert_eq!(
        storage.download(&private.0, "bill.pdf", true).await.status,
        200
    );
    let _ = std::fs::remove_dir_all(&folder);
}

/// A signed link to a private file: opened without credentials until it
/// expires; a link changed in any part, or without the signing key, is a
/// 404.
#[zeste::test(seed = "../../seed.sql")]
async fn a_signed_link_to_a_private_file(t: Test) {
    let db = t.db.clone();
    let folder = std::env::temp_dir().join(format!("zeste-signed-{}", std::process::id()));
    let storage = zeste::storage::Storage::local(&folder)
        .unwrap()
        .serve("/media")
        .private("books")
        .signing_key("a test key that is long enough to sign links");
    let book = storage
        .store(Some("books"), "ebook.epub", b"EPUB".to_vec())
        .await
        .unwrap();
    let hour = std::time::Duration::from_secs(3600);
    let link = storage
        .signed_url(&book.0, "Mon livre.epub", true, hour)
        .unwrap();
    assert!(
        link.starts_with(&format!("/download/{}?name=Mon%20livre.epub&exp=", book.0)),
        "{link}"
    );

    let app = sample::bare_app().with(storage.clone());
    let state = app.state(db);
    let (status, headers, body) = send(&app, &state, "GET", &link, None).await;
    assert_eq!((status, body.as_slice()), (200, b"EPUB".as_slice()));
    let disposition = header(&headers, "content-disposition").unwrap_or("");
    assert!(disposition.starts_with("attachment"), "{disposition}");
    // Changed: another name, another expiry, another file.
    for changed in [
        link.replace("Mon%20livre", "Other"),
        link.replace("&exp=", "&exp=9"),
        link.replace(&book.0, "books/xx/yy/other.epub"),
    ] {
        let (status, _, _) = send(&app, &state, "GET", &changed, None).await;
        assert_eq!(status, 404, "{changed}");
    }
    // Shown, not saved: a link of its own.
    let inline = storage.signed_url(&book.0, "b.epub", false, hour).unwrap();
    let (_, headers, _) = send(&app, &state, "GET", &inline, None).await;
    assert!(
        header(&headers, "content-disposition")
            .unwrap_or("")
            .starts_with("inline")
    );
    // Without a signing key: no link.
    let unsigned = zeste::storage::Storage::local(&folder).unwrap();
    assert!(unsigned.signed_url(&book.0, "b.epub", true, hour).is_err());
    let _ = std::fs::remove_dir_all(&folder);
}

/// The languages of an application with French its master, for the
/// storage's 404 below.
#[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
pub enum Spoken {
    Fr,
    En,
    Es,
}

/// The storage's 404 (a key not stored, a signed link that does not
/// hold) in the request's language, as the API's: zeste's messages.
#[zeste::test(seed = "../../seed.sql")]
async fn a_missing_file_is_said_in_the_request_s_language(t: Test) {
    let folder = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("zeste-media-lang");
    let storage = zeste::storage::Storage::local(&folder)
        .unwrap()
        .serve("/media");
    let app = sample::bare_app().languages::<Spoken>().with(storage);
    let state = app.state(t.db.clone());
    let detail = |body: Vec<u8>| serde_json::from_slice::<Value>(&body).unwrap()["detail"].clone();
    let path = "/media/ab/nothing.png";
    let (status, _, body) = request(&app, &state, None, "GET", path, None, &[]).await;
    assert_eq!(
        (status, detail(body)),
        (404, serde_json::json!("Pas trouvé."))
    );
    let english = [("accept-language", "en")];
    let (_, _, body) = request(&app, &state, None, "GET", path, None, &english).await;
    assert_eq!(detail(body), serde_json::json!("Not found."));
}
