//! Forms written as the API writes, from pages written as functions: a
//! creation read by the model's input (its types, a minimum, a unique
//! slug), refused with each field's message and the values sent written
//! back, then written and redirected; a change of an object, a checkbox
//! unticked; a deletion. On PostgreSQL. The book's "Forms and writes"
//! quotes it.
#![cfg(all(feature = "testing", feature = "pages"))]

use zeste::pages::{FormState, Html, Page, PageCall, PageError, Pages};
use zeste::prelude::*;
use zeste::testing::Client;

#[derive(Debug, Clone, Model, serde::Serialize)]
#[model(table = "pf_book")]
pub struct Book {
    pub id: BookId,
    #[column(max_length = 50, unique)]
    pub slug: String,
    pub title: String,
    pub year: i32,
    pub lent: bool,
}

// ANCHOR: input
/// What a librarian writes of a book: the model's input, as the API's.
#[zeste::input(model = Book, fields(slug, title, year, lent))]
pub struct BookIn {
    #[input(min = 1450)]
    pub year: _,
}
// ANCHOR_END: input

// ANCHOR: template
#[zeste::template("library/book_form.html")]
struct BookForm {
    form: FormState,
}
// ANCHOR_END: template

// ANCHOR: pages
async fn new_book(_page: PageCall) -> Result<Html, PageError> {
    Html::of(BookForm {
        form: FormState::new().with("year", 2026),
    })
}

async fn create_book(page: PageCall) -> Result<Html, PageError> {
    match page.create::<BookIn>().await? {
        Ok(_) => Ok(Html::redirect(&page.url("new_book", &[]))),
        Err(form) => Ok(Html::of(BookForm { form })?.status(422)),
    }
}

async fn edit_book(page: PageCall) -> Result<Html, PageError> {
    let book = page
        .object(Query::<Book>::new(), "slug", Book::slug())
        .await?;
    Html::of(BookForm {
        form: FormState::of(&book),
    })
}

async fn change_book(page: PageCall) -> Result<Html, PageError> {
    let book = page
        .object(Query::<Book>::new(), "slug", Book::slug())
        .await?;
    match page.update::<BookIn>(&book).await? {
        Ok(()) => Ok(Html::redirect(
            &page.url("edit_book", &[("slug", &book.slug)]),
        )),
        Err(form) => Ok(Html::of(BookForm { form })?.status(422)),
    }
}

async fn delete_book(page: PageCall) -> Result<Html, PageError> {
    let book = page
        .object(Query::<Book>::new(), "slug", Book::slug())
        .await?;
    page.delete(&book).await?;
    Ok(Html::redirect(&page.url("new_book", &[])))
}
// ANCHOR_END: pages

fn site() -> Pages {
    Pages::new()
        .page(
            Page::get("new_book")
                .every_path("livres/nouveau")
                .to(new_book),
        )
        .page(
            Page::post("create_book")
                .every_path("livres/nouveau")
                .to(create_book),
        )
        .page(
            Page::get("edit_book")
                .every_path("livres/{slug}/modifier")
                .to(edit_book),
        )
        .page(
            Page::post("change_book")
                .every_path("livres/{slug}/modifier")
                .to(change_book),
        )
        .page(
            Page::post("delete_book")
                .every_path("livres/{slug}/supprimer")
                .to(delete_book),
        )
}

async fn served(schema: &str) -> Option<(zeste::Application, zeste::db::Db)> {
    let app = zeste::Application::new("Library", "1").with(site());
    let db = zeste::testing::fresh_schema(&app, schema).await?;
    db.batch_execute(&zeste::schema::ddl(&[zeste::schema::Table::of::<Book>()]))
        .await
        .unwrap();
    Some((app, db))
}

/// A form posted to `path`.
async fn post(client: &Client, path: &str, body: &str) -> zeste::testing::Response {
    client
        .post(path)
        .body("application/x-www-form-urlencoded", body)
        .unchecked()
        .await
}

async fn titles(db: &zeste::db::Db) -> Vec<(String, i32, bool)> {
    let books = db
        .all(&Query::<Book>::new().order_by([Book::id().asc()]))
        .await
        .unwrap();
    books
        .into_iter()
        .map(|b| (b.title, b.year, b.lent))
        .collect()
}

#[tokio::test]
async fn a_form_creates_changes_and_deletes() {
    let Some((app, db)) = served("pages_forms").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let blank = client.get("/livres/nouveau").unchecked().await.text();
    assert!(blank.contains(r#"name="year" value="2026""#), "{blank}");

    // Refused: a year too early, a number that is not one, a title missing.
    let refused = post(&client, "/livres/nouveau", "slug=peste&title=&year=1200").await;
    assert_eq!(refused.status(), 422);
    let html = refused.text();
    assert!(html.contains(r#"name="slug" value="peste""#), "{html}");
    assert!(
        html.contains("Ensure this value is greater than or equal to 1450."),
        "{html}"
    );
    let refused = post(&client, "/livres/nouveau", "slug=peste&title=x&year=soon").await;
    assert!(
        refused
            .text()
            .contains(r#"<p class="error">Invalid value.</p>"#)
    );

    // Written, then redirected.
    let body = "slug=peste&title=La+Peste&year=1947&unchecked=lent&lent=true";
    let created = post(&client, "/livres/nouveau", body).await;
    assert_eq!(created.status(), 302, "{}", created.text());
    assert_eq!(titles(&db).await, [("La Peste".to_owned(), 1947, true)]);

    // The slug is taken: the input says so, as the API would.
    let taken = post(
        &client,
        "/livres/nouveau",
        "slug=peste&title=Autre&year=1950&unchecked=lent",
    )
    .await;
    assert_eq!(taken.status(), 422);
    assert!(taken.text().contains("already exists"), "{}", taken.text());

    // Changed: the form filled from the object, the checkbox unticked.
    let edit = client
        .get("/livres/peste/modifier")
        .unchecked()
        .await
        .text();
    assert!(edit.contains(r#"name="title" value="La Peste""#), "{edit}");
    assert!(
        edit.contains(r#"name="lent" value="true" checked"#),
        "{edit}"
    );
    let body = "slug=peste&title=La+Peste&year=1948&unchecked=lent";
    let changed = post(&client, "/livres/peste/modifier", body).await;
    assert_eq!(changed.status(), 302, "{}", changed.text());
    assert_eq!(titles(&db).await, [("La Peste".to_owned(), 1948, false)]);

    // Deleted.
    let deleted = post(&client, "/livres/peste/supprimer", "").await;
    assert_eq!(deleted.status(), 302);
    assert_eq!(titles(&db).await, []);
}
