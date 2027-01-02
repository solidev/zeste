//! The site over HTTP: its pages in each language, a list, a button, a
//! form, a feed.

use zeste::testing::Test;

#[test]
fn the_application_holds_together() {
    zeste::testing::check(&site::app());
}

#[test]
fn the_migrations_build_what_the_models_describe() {
    zeste::testing::check_database(&site::app());
}

#[zeste::test(app = site::app(), seed = "../seed.sql")]
async fn the_pages_in_each_language(t: Test) {
    let client = t.client();
    let home = client.get("/").await.text();
    assert!(home.contains("3 livres"), "{home}");
    assert!(
        home.contains(r#"<a href="/rayons/romans">Romans</a>"#),
        "{home}"
    );
    let home = client.get("/en").await.text();
    assert!(home.contains("3 books"), "{home}");
    let news = r#"<a href="/en/article/open-on-sundays">Open on Sundays</a>"#;
    assert!(home.contains(news), "{home}");

    let article = client.get("/en/article/open-on-sundays").await.text();
    assert!(article.contains("From January."), "{article}");
    // Its table, in English; a cell's text escaped, an address a link.
    for cell in [
        r#"<th scope="colgroup" colspan="2" class="align-right">Opening hours</th>"#,
        r#"<td>Sunday</td><td class="align-right">10:00</td><td class="align-right">&lt; 13:00</td>"#,
        r#"<a href="https://library.example/map">https://library.example/map</a>"#,
    ] {
        assert!(article.contains(cell), "{article}");
    }
    // Not translated: in French, and the page says so.
    let article = client.get("/es/articulo/ouvert-le-dimanche").await.text();
    assert!(article.contains("Dès janvier."), "{article}");
    assert!(article.contains("no está traducido"), "{article}");

    let nothing = client.get("/en/nowhere").unchecked().await;
    assert_eq!(nothing.status(), 404);
    assert!(nothing.text().contains("does not exist"));
    let css = client.get("/assets/site.css").unchecked().await;
    assert_eq!(css.status(), 200);
}

#[zeste::test(app = site::app(), seed = "../seed.sql")]
async fn the_lists_of_books(t: Test) {
    let client = t.client();
    let found = client.get("/livres?search=EDUCATION").await.text();
    assert!(found.contains("sentimentale"), "{found}");
    assert!(!found.contains("lieues"), "{found}");
    let shelf = client.get("/rayons/romans?ordering=year").await.text();
    assert!(shelf.contains("1869") && !shelf.contains("1771"), "{shelf}");
}

#[zeste::test(app = site::app(), seed = "../seed.sql")]
async fn a_member_borrows_a_book(t: Test) {
    let borrow = "/livres/vingt-mille-lieues/emprunter";
    let refused = t.client().post(borrow).unchecked().await;
    assert_ne!(refused.status(), 200);
    let alice = t.user("alice").await;
    let client = t.client().as_user(&alice);
    let done = client.post(borrow).unchecked().await;
    assert_eq!(done.header("location"), Some("/livres/vingt-mille-lieues"));
    let page = client.get("/livres/vingt-mille-lieues").await.text();
    assert!(page.contains("Emprunté."), "{page}");
    let left = client.get("/livres?available=true").await.text();
    assert!(!left.contains("lieues"), "{left}");
}

#[zeste::test(app = site::app(), seed = "../seed.sql")]
async fn a_message_and_the_feed(t: Test) {
    let client = t.client();
    let form = "application/x-www-form-urlencoded";
    let send = |body: &'static str| client.post("/en/contact").body(form, body).unchecked();
    assert_eq!(send("message=").await.status(), 422);
    let sent = send("message=Hello").await;
    assert!(sent.text().contains("Thank you."));
    let feed = client.get("/en/feed.xml").await.text();
    let link = "https://library.example/en/article/open-on-sundays";
    assert!(feed.contains(link), "{feed}");
    let sitemap = client.get("/sitemap.xml").await.text();
    assert!(sitemap.contains("/livres/education-sentimentale"));
}
