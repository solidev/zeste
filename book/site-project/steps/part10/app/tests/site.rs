//! The site, tested over HTTP: its pages answer, a page for the members
//! sends the anonymous to sign in, a librarian's form writes.

use zeste::testing::Test;

// ANCHOR: test
#[zeste::test(app = app::app(), seed = "../../seed.sql")]
async fn the_site(t: Test) {
    let client = t.client();

    let home = client.get("/").await;
    assert!(home.text().contains("5 books, 0 lent."));
    let dune = client.get("/books/dune").await;
    assert!(dune.text().contains("<h1>Dune</h1>"));
    let nothing = client.get("/books/nothing").unchecked().await;
    assert_eq!(nothing.status(), 404);

    // The anonymous are sent to sign in.
    let new = client.get("/books/new").unchecked().await;
    assert_eq!(new.header("location"), Some("/sign-in?next=%2Fbooks%2Fnew"));

    // A librarian adds a book.
    let librarian = client.as_identity(zeste::api::Identity {
        id: 1.into(),
        is_staff: true,
        ..Default::default()
    });
    let body = "title=Dune+Messiah&slug=dune-messiah&year=1969&author=1&unchecked=available&available=true";
    let created = librarian
        .post("/books/new")
        .body("application/x-www-form-urlencoded", body)
        .unchecked()
        .await;
    assert_eq!(created.header("location"), Some("/books/dune-messiah"));
}
// ANCHOR_END: test
