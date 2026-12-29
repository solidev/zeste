//! The images: sent, resized, their versions.

use super::*;

/// The lines' logo and gallery (`Logo`, `Images`), the images' size read
/// from their file (`Dimensions`), and their resized copies (`Sizes`).
#[zeste::test(seed = "../../seed.sql")]
async fn images(t: Test) {
    use base64::Engine;

    let db = t.db.clone();
    let folder = std::env::temp_dir().join(format!("zeste-images-{}", std::process::id()));
    let storage = zeste::storage::Storage::local(&folder)
        .unwrap()
        .serve("/media")
        .sizes(zeste::images::Sizes::new().only(&[32, 64, 128]));
    let app = sample::bare_app().with(storage);
    let state = app.state(db);
    let json = |bytes: Vec<u8>| serde_json::from_slice::<Value>(&bytes).unwrap();

    let (status, _, body) = send(
        &app,
        &state,
        "POST",
        "/lines",
        Some(serde_json::json!({ "code": "IMG", "name": "Les images" })),
    )
    .await;
    let line = json(body);
    assert_eq!(status, 201, "{line}");
    assert_eq!(line["logo"], Value::Null);
    assert_eq!(line["images"], serde_json::json!([]));
    let id = line["id"].as_i64().unwrap();
    let created_at = line["updated"].clone();

    // A logo, sent in a form: an image created, its size read.
    let (status, line) = send_form_as(
        &app,
        &state,
        "POST",
        &format!("/lines/{id}/set_logo"),
        form(
            &[("title", "Le logo")],
            &[("file", "logo.png", "image/png", &png(400, 200))],
        ),
    )
    .await;
    // An image created: 201, as a create.
    assert_eq!(status, 201, "{line}");
    let logo = line["logo"].as_i64().expect("a logo");
    // The line written as a save does: `Tracking`'s `updated`.
    assert_ne!(line["updated"], created_at, "{line}");
    let (status, _, body) = send(&app, &state, "GET", &format!("/lines/{id}/get_logo"), None).await;
    let image = json(body);
    assert_eq!(status, 200, "{image}");
    assert_eq!(
        (
            &image["width"],
            &image["height"],
            &image["mimetype"],
            &image["title"]
        ),
        (
            &serde_json::json!(400),
            &serde_json::json!(200),
            &serde_json::json!("image/png"),
            &serde_json::json!("Le logo")
        )
    );
    assert_eq!(image["file"]["name"], "logo.png");
    let url = image["file"]["url"].as_str().unwrap().to_owned();
    // In the images' folder (`#[input(folder = "images")]`).
    assert!(url.starts_with("/media/images/"), "{url}");
    // Anyone sees it; only the staff changes it.
    let (status, _, _) = request(
        &app,
        &state,
        None,
        "GET",
        &format!("/lines/{id}/get_logo"),
        None,
        &[],
    )
    .await;
    assert_eq!(status, 200);
    let (status, _, _) = request(
        &app,
        &state,
        None,
        "POST",
        &format!("/lines/{id}/unset_logo"),
        None,
        &[],
    )
    .await;
    assert_eq!(status, 401);

    // Its title changed (PATCH), not its file: `ImageChanges` has none,
    // what is sent of it is ignored.
    let other = base64::engine::general_purpose::STANDARD.encode(png(10, 10));
    let (status, _, body) = send(
        &app,
        &state,
        "PATCH",
        &format!("/lines/{id}/update_logo"),
        Some(serde_json::json!({
            "title": "Nouveau logo",
            "file": { "name": "autre.png", "type": "image/png", "content": other }
        })),
    )
    .await;
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    let (_, _, body) = send(&app, &state, "GET", &format!("/images/{logo}"), None).await;
    let image = json(body);
    assert_eq!(
        (&image["title"], &image["width"]),
        (&serde_json::json!("Nouveau logo"), &serde_json::json!(400))
    );

    // The gallery: an image in JSON, a file that is not one refused.
    let content = base64::engine::general_purpose::STANDARD.encode(png(30, 90));
    let (status, _, body) = send(
        &app,
        &state,
        "POST",
        &format!("/lines/{id}/add_image"),
        Some(serde_json::json!({ "file": { "name": "quai.png", "type": "image/png", "content": content }, "credits": "SNCF" })),
    )
    .await;
    let line = json(body);
    assert_eq!(status, 201, "{line}");
    let images = line["images"].as_array().unwrap().clone();
    assert_eq!(images.len(), 1);
    let image = images[0].as_i64().unwrap();
    let (status, body) = send_form_as(
        &app,
        &state,
        "POST",
        &format!("/lines/{id}/add_image"),
        form(&[], &[("file", "plan.pdf", "application/pdf", b"%PDF-1.4")]),
    )
    .await;
    assert_eq!(status, 400);
    assert!(
        body["file"][0]
            .as_str()
            .unwrap()
            .starts_with("Upload a valid image"),
        "{body}"
    );
    let (_, _, body) = send(&app, &state, "GET", &format!("/lines/{id}"), None).await;
    assert_eq!(
        json(body)["images"].as_array().unwrap().len(),
        1,
        "the refused one is not added"
    );

    let (status, _, body) = send(
        &app,
        &state,
        "PATCH",
        &format!("/lines/{id}/update_image"),
        Some(serde_json::json!({ "id": image, "title": "Le quai" })),
    )
    .await;
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    let (status, _, body) = send(
        &app,
        &state,
        "GET",
        &format!("/lines/{id}/get_image?image={image}"),
        None,
    )
    .await;
    let got = json(body);
    assert_eq!(status, 200, "{got}");
    assert_eq!(
        (&got["title"], &got["credits"], &got["height"]),
        (
            &serde_json::json!("Le quai"),
            &serde_json::json!("SNCF"),
            &serde_json::json!(90)
        )
    );
    // The logo is not in the gallery.
    let (status, _, body) = send(
        &app,
        &state,
        "GET",
        &format!("/lines/{id}/get_image?image={logo}"),
        None,
    )
    .await;
    assert_eq!(status, 404);
    assert_eq!(json(body)["detail"], "Image not found");

    // Shared with another line's gallery: removed from this one only, and
    // kept for the other.
    let (status, _, body) = send(
        &app,
        &state,
        "POST",
        "/lines",
        Some(serde_json::json!({ "code": "IMH", "name": "Les autres images" })),
    )
    .await;
    assert_eq!(status, 201);
    let other = json(body)["id"].as_i64().unwrap();
    state
        .db
        .link(
            &network_models::LINE_IMAGES,
            zeste::db::Id::new(other),
            zeste::db::Id::new(image),
        )
        .await
        .unwrap();
    let (status, _, body) = send(
        &app,
        &state,
        "POST",
        &format!("/lines/{id}/remove_image"),
        Some(serde_json::json!({ "pk": image })),
    )
    .await;
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    assert_eq!(json(body)["images"], serde_json::json!([]));
    let (status, _, body) = send(&app, &state, "GET", &format!("/lines/{other}"), None).await;
    assert_eq!(
        (status, json(body)["images"].clone()),
        (200, serde_json::json!([image]))
    );
    // Linked back, then removed from the other: nothing uses it, deleted.
    state
        .db
        .link(
            &network_models::LINE_IMAGES,
            zeste::db::Id::new(id),
            zeste::db::Id::new(image),
        )
        .await
        .unwrap();
    let (status, _, _) = send(
        &app,
        &state,
        "POST",
        &format!("/lines/{other}/remove_image"),
        Some(serde_json::json!({ "pk": image })),
    )
    .await;
    assert_eq!(status, 200);

    // Removed: unlinked and deleted.
    let (status, _, body) = send(
        &app,
        &state,
        "POST",
        &format!("/lines/{id}/remove_image"),
        Some(serde_json::json!({ "pk": image })),
    )
    .await;
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    assert_eq!(json(body)["images"], serde_json::json!([]));
    let (status, _, _) = send(&app, &state, "GET", &format!("/images/{image}"), None).await;
    assert_eq!(status, 404);

    // Resized copies of the logo, by their names.
    let stem = url.rsplit_once('.').unwrap().0.to_owned();
    let copy = |name: &str| format!("{stem}--{name}");
    for (name, kind, size) in [
        ("cover_64.webp", "image/webp", (64, 64)),
        ("contain_64_32_white.png", "image/png", (64, 32)),
        ("resize_128.webp", "image/webp", (128, 64)),
        ("cover_64.webp", "image/webp", (64, 64)),
    ] {
        let (status, headers, bytes) = send(&app, &state, "GET", &copy(name), None).await;
        assert_eq!(status, 200, "{name}");
        assert_eq!(header(&headers, "content-type"), Some(kind));
        let made = image::load_from_memory(&bytes).unwrap();
        assert_eq!((made.width(), made.height()), size, "{name}");
    }
    // Kept in the storage below _sizes/, not answered again from scratch.
    let storage = state
        .services
        .get::<zeste::storage::Storage>()
        .unwrap()
        .clone();
    let copies = storage.keys(Some("_sizes")).await.unwrap();
    assert_eq!(copies.len(), 3, "{copies:?}");
    // A size not allowed, an operation not known: not found.
    for name in ["cover_100.webp", "blur_3.webp"] {
        let (status, _, _) = send(&app, &state, "GET", &copy(name), None).await;
        assert_eq!(status, 404, "{name}");
    }

    // The logo unset: the line points to none, and the image, which
    // nothing else uses, is deleted.
    let (status, _, body) = send(
        &app,
        &state,
        "POST",
        &format!("/lines/{id}/unset_logo"),
        None,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(json(body)["logo"], Value::Null);
    let (status, _, _) = send(&app, &state, "GET", &format!("/images/{logo}"), None).await;
    assert_eq!(status, 404);
    let (status, _, _) = send(&app, &state, "GET", &format!("/lines/{id}/get_logo"), None).await;
    assert_eq!(status, 404);

    // A logo replaced: the previous one, which nothing else uses, deleted;
    // one another line points to, kept.
    let set_logo = |line: i64| {
        let (app, state) = (app.clone(), state.clone());
        async move {
            let (status, body) = send_form_as(
                &app,
                &state,
                "POST",
                &format!("/lines/{line}/set_logo"),
                form(
                    &[("title", "Un logo")],
                    &[("file", "l.png", "image/png", &png(20, 10))],
                ),
            )
            .await;
            assert_eq!(status, 201, "{body}");
            body["logo"].as_i64().unwrap()
        }
    };
    let first = set_logo(id).await;
    let second = set_logo(id).await;
    let (status, _, _) = send(&app, &state, "GET", &format!("/images/{first}"), None).await;
    assert_eq!(status, 404);
    state
        .db
        .execute_sql(
            "UPDATE network_line SET logo_id = $1 WHERE id = $2",
            &[
                zeste::query::Value::Int(second),
                zeste::query::Value::Int(other),
            ],
        )
        .await
        .unwrap();
    set_logo(id).await;
    let (status, _, _) = send(&app, &state, "GET", &format!("/images/{second}"), None).await;
    assert_eq!(status, 200);

    // An image sent to its own resource: its size read there too.
    let (status, body) = send_form_as(
        &app,
        &state,
        "POST",
        "/images",
        form(
            &[("title", "Seule")],
            &[("file", "seule.png", "image/png", &png(7, 5))],
        ),
    )
    .await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(
        (&body["width"], &body["height"]),
        (&serde_json::json!(7), &serde_json::json!(5))
    );

    let _ = std::fs::remove_dir_all(&folder);
}
