//! The catalogue, written as functions: the list of the books, a page
//! per book.

use catalog_models::{Author, Book};
use zeste::pages::{Html, Listed, PageCall, PageError};
use zeste::prelude::*;

/// A book as the list shows it: its title, its URL.
pub struct Line {
    pub title: String,
    pub year: i32,
    pub url: String,
}

/// The list's template.
#[zeste::template("books.html")]
struct BooksPage {
    list: Listed<Line>,
}

/// `GET /books`: the books, by title, ten a page.
pub async fn books(page: PageCall) -> Result<Html, PageError> {
    let list = page
        .listing(Query::<Book>::new())
        .order("title", Book::title())
        .default_order(&["title"])
        .size(10)
        .rows()
        .await?;
    let list = list.map(|book| Line {
        url: page.url("book", &[("slug", &book.slug)]),
        title: book.title,
        year: book.year,
    });
    Html::of(BooksPage { list })
}

/// A book's template.
#[zeste::template("book.html")]
struct BookPage {
    book: Book,
    author: Author,
}

/// `GET /books/{slug}`: the book, and who wrote it; the 404 page for a
/// slug no book has.
pub async fn book(page: PageCall) -> Result<Html, PageError> {
    let book = page.object(Query::<Book>::new(), "slug", Book::slug()).await?;
    let query = Query::<Author>::new().filter(Author::id().eq(book.author_id));
    let author = page.ctx.db.first(&query).await?.ok_or(PageError::NotFound)?;
    Html::of(BookPage { book, author })
}
