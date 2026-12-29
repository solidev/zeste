//! A list page and a detail page written as functions, with what a
//! resource's list has: the rows a page may show, a filterset, a search,
//! an ordering, pages of rows and the links between them; the object of
//! a detail page by its slug; a frame every page shares, made once per
//! request (`Common`). On PostgreSQL. The book's "Lists and details"
//! quotes it.
#![cfg(all(feature = "testing", feature = "pages"))]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

use zeste::FilterSet;
use zeste::api::Match;
use zeste::pages::{Common, Html, Listed, Page, PageCall, PageError, Pages};
use zeste::prelude::*;
use zeste::testing::Client;

#[derive(Debug, Clone, Model)]
#[model(table = "pl_book")]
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
    #[filter(path = Book::year())]
    pub year: Option<i32>,
}

/// The site's frame: made once per request, whoever asks.
pub struct Frame {
    pub title: &'static str,
}

static FRAMES: AtomicUsize = AtomicUsize::new(0);

impl Common for Frame {
    async fn make(_page: &PageCall) -> Result<Frame, PageError> {
        FRAMES.fetch_add(1, SeqCst);
        Ok(Frame {
            title: "La bibliothèque",
        })
    }
}

// ANCHOR: list
async fn books(page: PageCall) -> Result<Html, PageError> {
    let list: Listed<Book> = page
        .listing(Query::<Book>::new())
        .filters::<BookFilters>()
        .search(Book::title(), Match::UnaccentContains)
        .order("title", Book::title())
        .order("year", Book::year())
        .default_order(&["title"])
        .size(2)
        .rows()
        .await?;
    let frame: Arc<Frame> = page.common().await?;
    let again: Arc<Frame> = page.common().await?; // the same, not made again
    assert!(Arc::ptr_eq(&frame, &again));
    let titles: Vec<&str> = list.rows.iter().map(|b| b.title.as_str()).collect();
    Html::of(format!(
        "{}: {} | page {}/{} | next {:?} | year {} | {:?}",
        frame.title,
        titles.join(", "),
        list.nav.page,
        list.nav.pages.unwrap_or(0),
        list.next_url(),
        list.order_url("year"),
        list.problem,
    ))
}

async fn book(page: PageCall) -> Result<Html, PageError> {
    let book = page
        .object(Query::<Book>::new(), "slug", Book::slug())
        .await?;
    Html::of(format!("{} ({})", book.title, book.year))
}

/// The catalogue's template: the list as its rows' lines.
#[zeste::template("library/books.html")]
struct BooksPage {
    list: Listed<Line>,
}

/// A book as the list shows it, its URL written.
struct Line {
    title: String,
    year: i32,
    url: String,
}

async fn catalogue(page: PageCall) -> Result<Html, PageError> {
    let list = page
        .listing(Query::<Book>::new())
        .order("title", Book::title())
        .order("year", Book::year())
        .default_order(&["title"])
        .size(2)
        .rows()
        .await?;
    let list = list.map(|book| Line {
        url: page.url("book", &[("slug", &book.slug)]),
        title: book.title,
        year: book.year,
    });
    Html::of(BooksPage { list })
}

fn site() -> Pages {
    Pages::new()
        .page(Page::get("catalogue").every_path("catalogue").to(catalogue))
        .page(Page::get("books").every_path("livres").to(books))
        .page(Page::get("book").every_path("livres/{slug}").to(book))
}
// ANCHOR_END: list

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
async fn a_list_page_written_as_a_function() {
    let Some((app, db)) = served("pages_listing").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let text = async |path: &str| client.get(path).unchecked().await.text();
    let frames = FRAMES.load(SeqCst);
    assert_eq!(
        text("/livres").await,
        "La bibliothèque: Étranger, La Peste | page 1/2 | \
         next Some(\"/livres?page=2\") | year /livres?ordering=year | None"
    );
    assert_eq!(FRAMES.load(SeqCst), frames + 1, "one frame per request");
    assert_eq!(
        text("/livres?page=2").await,
        "La bibliothèque: Zazie dans le métro | page 2/2 | next None | \
         year /livres?ordering=year | None"
    );
    // Ordered by year, then the other way: its link says `-year`.
    assert_eq!(
        text("/livres?ordering=year").await,
        "La bibliothèque: Étranger, La Peste | page 1/2 | \
         next Some(\"/livres?ordering=year&page=2\") | year /livres?ordering=-year | None"
    );
    // A search without accents; a filter.
    assert!(
        text("/livres?search=etranger")
            .await
            .contains(": Étranger |")
    );
    assert!(
        text("/livres?lent=false")
            .await
            .contains(": La Peste, Zazie dans le métro |")
    );
    // A filter's value that does not read: the list without it, said.
    let wrong = text("/livres?year=soon").await;
    assert!(wrong.contains(": Étranger, La Peste |"), "{wrong}");
    assert!(
        wrong.ends_with("Some(\"year: Enter a number.\")"),
        "{wrong}"
    );
}

#[tokio::test]
async fn a_list_in_its_template() {
    let Some((app, db)) = served("pages_listing_template").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let html = client
        .get("/catalogue?ordering=year")
        .unchecked()
        .await
        .text();
    for part in [
        r#"<th><a href="/catalogue?ordering=-year">Année</a></th>"#,
        r#"<tr><td><a href="/livres/etranger">Étranger</a></td><td>1942</td></tr>"#,
        r#"<a href="/catalogue?ordering=year&#38;page=2">→</a>"#,
    ] {
        assert!(html.contains(part), "{part}\n{html}");
    }
}

#[tokio::test]
async fn a_detail_page_by_its_slug() {
    let Some((app, db)) = served("pages_detail").await else {
        return;
    };
    let client = Client::new(&app, &db);
    assert_eq!(
        client.get("/livres/peste").unchecked().await.text(),
        "La Peste (1947)"
    );
    assert_eq!(client.get("/livres/rien").unchecked().await.status(), 404);
}
