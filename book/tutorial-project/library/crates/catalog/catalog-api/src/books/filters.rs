//! Book filters.

use catalog_models::{AuthorId, Book, BookStatus};
use zeste::FilterSet;

/// What the list of books filters on.
#[derive(Debug, Default, FilterSet)]
#[filterset(model = Book)]
pub struct BookFilters {
    /// `?author=2`: the books of one author.
    #[filter(path = Book::author_id())]
    pub author: Option<AuthorId>,
    /// `?published_after=1970`
    #[filter(path = Book::year(), lookup = gt)]
    pub published_after: Option<i32>,
    /// `?published_before=1970`
    #[filter(path = Book::year(), lookup = lt)]
    pub published_before: Option<i32>,
    /// `?status=withdrawn`
    #[filter(path = Book::status())]
    pub status: Option<BookStatus>,
}
