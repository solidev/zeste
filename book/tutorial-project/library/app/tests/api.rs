//! The story of the tutorial, over HTTP.

use catalog_api::books::BookResource;
use serde_json::{Value, json};
use zeste::testing::Test;

/// Alice signs in, borrows a book, and gives it back.
#[zeste::test(sql = "fixtures/library.sql")]
async fn a_member_borrows_a_book_and_gives_it_back(t: Test) {
    // A member, with a password to sign in with.
    t.user("alice").password("wonderland1").await;

    // Anonymous users cannot see the loans.
    t.client().get("/loans").await.assert_status(401);

    // Alice signs in (`POST /auth/token`), borrows the book, then gives it back.
    let alice = t.client().sign_in("alice", "wonderland1").await;
    let loan = alice.post("/loans").json(&json!({"book": 1})).await;
    let loan = loan.assert_status(201).json();
    assert_eq!(loan["returned_on"], Value::Null);

    let given_back = alice
        .post(&format!("/loans/{}/give_back", loan["id"]))
        .await;
    assert!(given_back.assert_status(200).json()["returned_on"].is_string());
}

/// A book read back as its output, and what reading it costs.
#[zeste::test(sql = "fixtures/library.sql")]
async fn a_book_is_read_with_its_author(t: Test) {
    let bob = t.user("bob").await;
    let client = t.client().as_user(&bob);

    // `BookResource`'s answer, typed: a key of another table would not
    // compile.
    let dune = client
        .retrieve::<BookResource>(1)
        .include("author_details")
        .await;
    assert_eq!(dune.title.as_deref(), Some("Dune"));
    assert_eq!(
        dune.author_details
            .and_then(|author| author.name)
            .as_deref(),
        Some("Frank Herbert")
    );

    // The list and its authors: three statements (the count, the page,
    // its authors), however many books.
    let listed = t.queries(client.get("/books?include=author_details")).await;
    listed.assert_count(3);
    listed.value.assert_status(200);
}
