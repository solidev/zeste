//! A page set's forms and its own pages: the librarians create, change
//! and delete books through the model's input; a member borrows one
//! through a page of the set's own (`#[own_pages]`). The same writes as
//! `pages_forms.rs` makes from functions. On PostgreSQL. The book's "Page
//! sets" quotes it.
#![cfg(all(feature = "testing", feature = "pages", feature = "cli"))]

use askama::Template;
use zeste::api::Identity;
use zeste::pages::{
    DetailTemplate, FormState, FormTemplate, Html, PageCall, PageError, PageSet, Pages, own_pages,
};
use zeste::prelude::*;
use zeste::testing::Client;

#[derive(Debug, Clone, Model, serde::Serialize)]
#[model(table = "psf_book")]
pub struct Book {
    pub id: BookId,
    #[column(max_length = 50, unique)]
    pub slug: String,
    pub title: String,
    pub year: i32,
    pub lent: bool,
}

#[zeste::input(model = Book, fields(slug, title, year, lent))]
pub struct BookIn {
    #[input(min = 1450)]
    pub year: _,
}

// ANCHOR: set
/// The catalogue's back office: the librarians write it, the members
/// borrow.
#[derive(PageSet)]
#[pages(
    model = Book,
    path = "livres",
    name = "books",
    lookup = slug,
    input = BookIn,
    detail(template = BookDetail),
    create(template = BookForm, path = "nouveau"),
    update(template = BookForm, path = "modifier"),
    delete(template = BookDelete, path = "supprimer"),
    own_pages,
)]
#[rule(staff)]
#[rule(authenticated, actions(detail, borrow))]
pub struct BookPages;

#[own_pages]
impl BookPages {
    /// A member borrows the book: a button on its page.
    #[page(POST, detail, path = "emprunter")]
    async fn borrow(page: PageCall, book: Book) -> Result<Html, PageError> {
        let update = Update::<Book>::new()
            .set(Book::lent(), true)
            .filter(Book::id().eq(book.id));
        page.ctx.db.execute(&update).await?;
        Ok(Html::redirect(
            &page.url("books:detail", &[("slug", &book.slug)]),
        ))
    }
}
// ANCHOR_END: set

// ANCHOR: templates
/// The create and update forms: one template, the object for a change.
#[zeste::template("library/book_form.html")]
pub struct BookForm {
    form: FormState,
}

impl FormTemplate<Book> for BookForm {
    async fn new(form: FormState, _: Option<Book>, _: &PageCall) -> Result<BookForm, PageError> {
        Ok(BookForm { form })
    }
}
// ANCHOR_END: templates

#[derive(Template)]
#[template(
    source = "<h1>{{ book.title }}</h1>{% if book.lent %}<p>lent</p>{% endif %}",
    ext = "html"
)]
pub struct BookDetail {
    book: Book,
}

impl DetailTemplate<Book> for BookDetail {
    async fn new(book: Book, _: &PageCall) -> Result<BookDetail, PageError> {
        Ok(BookDetail { book })
    }
}

#[derive(Template)]
#[template(
    source = "<form method=\"post\">Delete {{ book.title }}? <button>Yes</button></form>",
    ext = "html"
)]
pub struct BookDelete {
    book: Book,
}

impl DetailTemplate<Book> for BookDelete {
    async fn new(book: Book, _: &PageCall) -> Result<BookDelete, PageError> {
        Ok(BookDelete { book })
    }
}

async fn served(schema: &str) -> Option<(zeste::Application, zeste::db::Db)> {
    let app = zeste::Application::new("Library", "1").with(Pages::new().set::<BookPages>());
    let db = zeste::testing::fresh_schema(&app, schema).await?;
    db.batch_execute(&zeste::schema::ddl(&[zeste::schema::Table::of::<Book>()]))
        .await
        .unwrap();
    Some((app, db))
}

fn user(id: i64, is_staff: bool) -> Identity {
    Identity {
        id: id.into(),
        is_staff,
        ..Default::default()
    }
}

async fn post(client: &Client, path: &str, body: &str) -> zeste::testing::Response {
    client
        .post(path)
        .body("application/x-www-form-urlencoded", body)
        .unchecked()
        .await
}

#[tokio::test]
async fn a_page_set_writes_and_has_pages_of_its_own() {
    let Some((app, db)) = served("pageset_forms").await else {
        return;
    };
    let staff = Client::new(&app, &db).as_identity(user(1, true));
    let member = Client::new(&app, &db).as_identity(user(2, false));
    assert_eq!(staff.get("/livres/nouveau").unchecked().await.status(), 200);
    assert_eq!(
        member.get("/livres/nouveau").unchecked().await.status(),
        403
    );

    let refused = post(
        &staff,
        "/livres/nouveau",
        "slug=peste&title=La+Peste&year=1200&unchecked=lent",
    )
    .await;
    assert_eq!(refused.status(), 422);
    assert!(refused.text().contains("greater than or equal to 1450"));
    let created = post(
        &staff,
        "/livres/nouveau",
        "slug=peste&title=La+Peste&year=1947&unchecked=lent",
    )
    .await;
    assert_eq!(created.header("location"), Some("/livres/peste"));

    let edit = staff.get("/livres/peste/modifier").unchecked().await.text();
    assert!(edit.contains(r#"name="year" value="1947""#), "{edit}");
    let body = "slug=la-peste&title=La+Peste&year=1947&unchecked=lent";
    let changed = post(&staff, "/livres/peste/modifier", body).await;
    assert_eq!(changed.header("location"), Some("/livres/la-peste"));

    // A member borrows it: the set's own page.
    let borrowed = post(&member, "/livres/la-peste/emprunter", "").await;
    assert_eq!(borrowed.header("location"), Some("/livres/la-peste"));
    let detail = member.get("/livres/la-peste").unchecked().await.text();
    assert_eq!(detail, "<h1>La Peste</h1><p>lent</p>");
    assert_eq!(
        post(&member, "/livres/la-peste/supprimer", "")
            .await
            .status(),
        403
    );

    assert!(
        staff
            .get("/livres/la-peste/supprimer")
            .unchecked()
            .await
            .text()
            .contains("Delete La Peste?")
    );
    let deleted = post(&staff, "/livres/la-peste/supprimer", "").await;
    assert_eq!(deleted.header("location"), Some("/"));
    assert_eq!(
        member.get("/livres/la-peste").unchecked().await.status(),
        404
    );
}

#[test]
fn a_page_sets_own_pages_are_listed() {
    let app = zeste::Application::new("Library", "1").with(Pages::new().set::<BookPages>());
    let routes = zeste::cli::routes(&app);
    for line in [
        "/livres/nouveau                          POST  the page `books:create_sent`, staff",
        "/livres/{slug}/emprunter                 POST  the page `books:borrow`, staff or signed in",
    ] {
        assert!(routes.contains(line), "{line}\n{routes}");
    }
    assert!(
        app.plugin_problems().is_empty(),
        "{:?}",
        app.plugin_problems()
    );
    assert_eq!(<BookPages as zeste::pages::OwnPages>::NAMES, ["borrow"]);
}
