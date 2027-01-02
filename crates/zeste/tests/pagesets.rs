//! A page set (`#[derive(PageSet)]`): the list and the detail of a model
//! declared as a resource is, with its rules, search, ordering, filters
//! and lookup; its templates given what their page read and the page's
//! call, to add what they show besides. The same pages as
//! `pages_listing.rs` writes as functions. On PostgreSQL. The book's
//! "Page sets" quotes it.
#![cfg(all(feature = "testing", feature = "pages", feature = "cli"))]

use askama::Template;
use zeste::FilterSet;
use zeste::pages::{
    DetailTemplate, Html, ListTemplate, Listed, Page, PageCall, PageError, PageSet, Pages,
};
use zeste::prelude::*;
use zeste::testing::Client;

#[derive(Debug, Clone, Model)]
#[model(table = "ps_book")]
pub struct Book {
    pub id: BookId,
    pub slug: String,
    pub title: String,
    pub year: i32,
    pub lent: bool,
}

#[derive(Debug, Default, FilterSet)]
#[filterset(model = Book)]
pub struct BookFilters {
    #[filter(path = Book::lent())]
    pub lent: Option<bool>,
}

// ANCHOR: set
/// The catalogue: everyone reads the list, the signed-in each book.
#[derive(PageSet)]
#[pages(
    model = Book,
    path = "livres",
    name = "books",
    lookup = slug,
    filters = BookFilters,
    list(template = BookList, page_size = 2),
    detail(template = BookDetail),
)]
#[rule(anyone, actions(list))]
#[rule(authenticated)]
#[search(Book::title(), unaccent)]
#[ordering(by(title, year), default("title"))]
pub struct BookPages;
// ANCHOR_END: set

// ANCHOR: like
/// The API's books: what a page set `like` it takes.
#[zeste::serializer(model = Book, fields = all)]
pub struct BookOut {}

#[derive(zeste::Resource)]
#[resource(model = Book, path = "api/books", out = BookOut, filters = BookFilters, walk = "2s")]
#[rule(staff)]
#[search(Book::title(), unaccent)]
#[ordering(by(title, year), default("title"))]
pub struct BookResource;

/// The same list, its filters, search and ordering the resource's; its
/// rules its own (the API is the staff's, the catalogue everyone's).
#[derive(PageSet)]
#[pages(model = Book, path = "catalogue", like = BookResource, list(template = BookList))]
#[rule(anyone)]
pub struct CataloguePages;
// ANCHOR_END: like

// ANCHOR: templates
/// The list's template: a line per book, its URL written.
#[zeste::template("library/books.html")]
pub struct BookList {
    list: Listed<Line>,
}

pub struct Line {
    title: String,
    year: i32,
    url: String,
}

impl ListTemplate<Book> for BookList {
    async fn new(list: Listed<Book>, page: &PageCall) -> Result<BookList, PageError> {
        let list = list.map(|book| Line {
            url: page.url("books:detail", &[("slug", &book.slug)]),
            title: book.title,
            year: book.year,
        });
        Ok(BookList { list })
    }
}

/// The detail's template: the book, and what else the page shows (here,
/// how many books the library has: another query).
#[derive(Template)]
#[template(
    source = "<h1>{{ book.title }}</h1><p>{{ book.year }}, 1 of {{ count }}</p>",
    ext = "html"
)]
pub struct BookDetail {
    book: Book,
    count: i64,
}

impl DetailTemplate<Book> for BookDetail {
    async fn new(book: Book, page: &PageCall) -> Result<BookDetail, PageError> {
        let count = page.ctx.db.count(&Query::<Book>::new()).await?;
        Ok(BookDetail { book, count })
    }
}
// ANCHOR_END: templates

fn site() -> Pages {
    Pages::new()
        .page(Page::get("sign_in").every_path("connexion").to(sign_in))
        .set::<BookPages>()
        .set::<CataloguePages>()
        .sign_in("sign_in")
}

async fn sign_in(_: PageCall) -> Result<Html, PageError> {
    Html::of("sign in")
}

async fn served(schema: &str) -> Option<(zeste::Application, zeste::db::Db)> {
    let app = zeste::Application::new("Library", "1").with(site());
    let db = zeste::testing::fresh_schema(&app, schema).await?;
    // The search without accents needs `unaccent`: in `public`, which
    // every test's `search_path` keeps; one test at a time.
    db.batch_execute(
        "SELECT pg_advisory_xact_lock(7226392130127071);
         CREATE EXTENSION IF NOT EXISTS unaccent WITH SCHEMA public;",
    )
    .await
    .unwrap();
    db.batch_execute(&zeste::schema::ddl(&[zeste::schema::Table::of::<Book>()]))
        .await
        .unwrap();
    let books = [
        (1, "zazie", "Zazie dans le métro", 1959, false),
        (2, "etranger", "Étranger", 1942, true),
        (3, "peste", "La Peste", 1947, false),
    ];
    for (id, slug, title, year, lent) in books {
        let insert = Insert::<Book>::new()
            .value(Book::id(), BookId::new(id))
            .value(Book::slug(), slug)
            .value(Book::title(), title)
            .value(Book::year(), year)
            .value(Book::lent(), lent);
        db.insert(&insert).await.unwrap();
    }
    Some((app, db))
}

#[tokio::test]
async fn a_page_set_serves_its_list_and_details() {
    let Some((app, db)) = served("pagesets").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let html = client.get("/livres?ordering=year").unchecked().await.text();
    for part in [
        r#"<th><a href="/livres?ordering=-year">Année</a></th>"#,
        r#"<tr><td><a href="/livres/etranger">Étranger</a></td><td>1942</td></tr>"#,
        r#"<a href="/livres?ordering=year&#38;page=2">→</a>"#,
    ] {
        assert!(html.contains(part), "{part}\n{html}");
    }
    let html = client
        .get("/livres?search=etranger&lent=true")
        .unchecked()
        .await
        .text();
    assert!(
        html.contains(">Étranger</a>") && !html.contains("Peste"),
        "{html}"
    );

    // The detail: for the signed-in; the anonymous sent to sign in.
    let anonymous = client.get("/livres/peste").unchecked().await;
    assert_eq!(
        anonymous.header("location"),
        Some("/connexion?next=%2Flivres%2Fpeste")
    );
    let member = client.as_identity(zeste::api::Identity {
        id: 7.into(),
        ..Default::default()
    });
    assert_eq!(
        member.get("/livres/peste").unchecked().await.text(),
        "<h1>La Peste</h1><p>1947, 1 of 3</p>"
    );
    assert_eq!(member.get("/livres/rien").unchecked().await.status(), 404);

    // `like = BookResource`: its `walk`, too.
    assert_eq!(
        <CataloguePages as zeste::pages::PageSet>::WALK,
        Some(std::time::Duration::from_secs(2))
    );
    // `like = BookResource`: the resource's search, filter and ordering.
    let html = client
        .get("/catalogue?search=etranger&lent=true&ordering=-year")
        .unchecked()
        .await
        .text();
    assert!(
        html.contains(">Étranger</a>") && !html.contains("Peste"),
        "{html}"
    );
}

#[test]
fn a_page_set_in_zeste_routes() {
    let app = zeste::Application::new("Library", "1").with(site());
    let routes = zeste::cli::routes(&app);
    assert!(
        routes.contains(
            "/livres                                  GET   the page `books:list`, anyone"
        ),
        "{routes}"
    );
    assert!(
        routes.contains(
            "/livres/{slug}                           GET   the page `books:detail`, signed in"
        ),
        "{routes}"
    );
    assert_eq!(<BookPages as PageSet>::LOOKUP, "slug");
}
