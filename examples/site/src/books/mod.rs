//! The books' pages: their list, each one's page, a button to borrow it.
//! A page set: what a resource is to an API.

use zeste::FilterSet;
use zeste::pages::{
    DetailTemplate, Html, ListTemplate, Listed, PageCall, PageError, PageSet, own_pages,
};
use zeste::prelude::*;
use zeste::translate::tr;

use crate::Lang;
use crate::frame::{self, Frame};
use crate::models::Book;

/// What the lists of books can be filtered on: `?available=true`.
#[derive(Debug, Default, FilterSet)]
#[filterset(model = Book)]
pub struct BookFilters {
    #[filter(path = Book::available())]
    pub available: Option<bool>,
}

// ANCHOR: set
/// Everyone reads the books; who is signed in borrows them.
#[derive(PageSet)]
#[pages(model = Book, lang = Lang, name = "books", lookup = slug, filters = BookFilters,
        path(Fr = "livres", En = "books", Es = "libros"),
        list(template = BookList, page_size = 20), detail(template = BookDetail), own_pages)]
#[rule(anyone, actions(list, detail))]
#[rule(authenticated, actions(borrow))]
#[search(Book::title(), unaccent)]
#[ordering(by(title, year), default("title"))]
pub struct BookPages;
// ANCHOR_END: set

// ANCHOR: own-pages
#[own_pages]
impl BookPages {
    /// A member borrows the book: a button on its page.
    #[page(POST, detail, path = "emprunter")] // POST /livres/{slug}/emprunter, books:borrow
    async fn borrow(page: PageCall<Lang>, book: Book) -> Result<Html, PageError> {
        let update = Update::<Book>::new()
            .set(Book::available(), false)
            .filter(Book::id().eq(book.id));
        page.ctx.db.execute(&update).await?;
        Ok(Html::redirect(&url(&page, "detail", &book)))
    }
}
// ANCHOR_END: own-pages

/// A list of books.
#[zeste::template("list.html")]
pub struct BookList {
    pub frame: Frame,
    /// Each book, and its page's address.
    pub list: Listed<(Book, String)>,
}

impl ListTemplate<Book, Lang> for BookList {
    async fn new(list: Listed<Book>, page: &PageCall<Lang>) -> Result<Self, PageError> {
        let list = list.map(|book| {
            let url = url(page, "detail", &book);
            (book, url)
        });
        let frame = frame::frame(page).await?;
        Ok(BookList { frame, list })
    }
}

/// A book's page.
#[zeste::template("detail.html")]
pub struct BookDetail {
    pub frame: Frame,
    pub borrow: String,
    pub book: Book,
}

impl DetailTemplate<Book, Lang> for BookDetail {
    async fn new(book: Book, page: &PageCall<Lang>) -> Result<Self, PageError> {
        Ok(BookDetail {
            frame: frame::frame(page).await?,
            borrow: url(page, "borrow", &book),
            book,
        })
    }
}

/// The address of the page `name` of a book.
fn url(page: &PageCall<Lang>, name: &str, book: &Book) -> String {
    page.url(&format!("books:{name}"), &[("slug", &book.slug)])
}
