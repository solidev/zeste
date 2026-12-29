//! The lab, on PostgreSQL: each test in a transaction rolled back, its
//! files in cargo's folder for the tests.

use services::articles::Article;
use services::jobs::ForgetImports;
use zeste::embed::FillVectors;
use zeste::prelude::*;
use zeste::storage::Storage;
use zeste::testing::{Multipart, Test};

/// The application, its files apart.
fn app() -> zeste::Application {
    let folder = concat!(env!("CARGO_TARGET_TMPDIR"), "/services");
    let storage = Storage::local(folder).expect("a folder");
    services::app_with(storage.serve("/media"))
}

#[test]
fn the_application_holds_together() {
    zeste::testing::check(&app());
}

#[test]
fn the_migrations_build_what_the_models_describe() {
    zeste::testing::check_database(&app());
}

/// Two scans sent, their index made by the job, downloaded; the owner's
/// mail; the events the browser missed.
#[zeste::test(app = app())]
async fn a_project_is_scanned_and_indexed(t: Test) {
    let ada = t.user("ada").email("ada@example.com").await;
    let client = t.client().as_user(&ada);
    let project = serde_json::json!({ "name": "Letters" });
    let project = client.post("/projects").json(&project).await;
    let id = project.assert_status(201).json()["id"].clone();
    let path = |rest: &str| format!("/projects/{id}/{rest}");

    let pdf = "application/pdf";
    let form = Multipart::new()
        .file("scans", "a.pdf", pdf, b"%PDF a".to_vec())
        .file("scans", "b.pdf", pdf, b"%PDF bb".to_vec());
    let sent = client.post(&path("scans")).multipart(form).await;
    assert_eq!(sent.json(), serde_json::json!(["a.pdf", "b.pdf"]));

    client.post(&path("index")).await.assert_status(202);
    let ran = t.jobs().run_all().await;
    assert_eq!(ran[0].1, zeste::jobs::Outcome::Done, "{ran:?}");
    let index = client.get(&path("exports/index.txt")).await;
    assert_eq!(index.header("cache-control"), Some("private, max-age=3600"));
    assert_eq!(index.text(), "a.pdf\t6\nb.pdf\t7\n");
    client.get(&path("exports/x")).await.assert_status(404);
    assert_eq!(t.mail()[0].recipients(), ["ada@example.com"]);

    let events = client.get(&path("events")).await.text();
    assert!(events.contains("event: progress\nid: 1\n"), "{events}");
    assert!(events.contains("event: finished"), "{events}");
    let resumed = client.header("last-event-id", "1");
    let resumed = resumed.get(&path("events")).await.text();
    assert!(!resumed.contains("event: progress"), "{resumed}");

    // Another user's project is not there.
    let bob = t.user("bob").await;
    let bob = t.client().as_user(&bob);
    bob.get(&path("exports/index.txt")).await.assert_status(404);
}

/// A GIF of 40 by 30, a dot in its corner.
const GIF: &[u8] = b"GIF89a\x28\0\x1e\0\x80\0\0\0\0\0\xff\xff\xff\
    \x2c\0\0\0\0\x01\0\x01\0\0\x02\x02\x44\x01\0;";

#[zeste::test(app = app())]
async fn a_photo_has_its_size(t: Test) {
    let staff = t.user("ada").staff().await;
    let form = Multipart::new().text("title", "The reading room").file(
        "image",
        "room.gif",
        "image/gif",
        GIF.to_vec(),
    );
    let photo = t.client().as_user(&staff).post("/photos");
    let photo = photo.multipart(form).await.assert_status(201).json();
    assert_eq!(
        (&photo["image_width"], &photo["image_height"]),
        (&40.into(), &30.into())
    );
}

#[zeste::test(app = app())]
async fn an_article_and_its_behaviours(t: Test) {
    let staff = t.user("ada").staff().await;
    let client = t.client().as_user(&staff);
    let mut ids = Vec::new();
    for name in ["Paper", "Ink"] {
        let article = serde_json::json!({
            "name": name, "content_src": "**Old**", "flags": ["import:new", "read"],
        });
        let article = client.post("/articles").json(&article).await;
        let article = article.assert_status(201).json();
        assert_eq!(article["content_html"], "<p><strong>Old</strong></p>\n");
        ids.push(article["id"].clone());
    }
    let flags = client.get("/articles/get_flags").await.json();
    assert_eq!(flags, serde_json::json!([{ "flag": "read", "count": 2 }]));

    let jobs = t.jobs();
    let queue = jobs.jobs();
    queue.queue(&t.db, FillVectors::default()).await.unwrap();
    queue.queue(&t.db, ForgetImports { days: 0 }).await.unwrap();
    jobs.run_all().await;
    let near = client.get(&format!("/articles/{}/similar", ids[0])).await;
    assert_eq!(near.json()[0]["name"], "Ink");
    let marked = Query::<Article>::new().filter(Article::flags().contains(["import:new"]));
    assert_eq!(t.db.count(&marked).await.unwrap(), 0);
}

/// Signing up, by the lab's own input; reading oneself.
#[zeste::test(app = app())]
async fn a_user_signs_up(t: Test) {
    let form = serde_json::json!({
        "username": "alan", "email": "alan@example.com", "full_name": "Alan",
        "password": "a long enough one",
    });
    let done = t.client().post("/auth/register").json(&form).await;
    done.assert_status(201);
    assert_eq!(t.mail().len(), 1);

    let ada = t.user("ada").await;
    let client = t.client().as_user(&ada);
    let changed = client.patch("/auth/me");
    let changed = changed
        .json(&serde_json::json!({ "full_name": "Ada L." }))
        .await;
    assert_eq!(changed.json()["full_name"], "Ada L.");
}
