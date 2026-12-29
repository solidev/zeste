//! Book filters.

use catalog_models::Book;
use zeste::FilterSet;

/// What the list of books filters on.
#[derive(Debug, Default, FilterSet)]
#[filterset(model = Book)]
pub struct BookFilters {
    // zeste: syntax reminder, delete when done ------------------------
    // #[filter(path = Book::name())]                  pub name: Option<String>,
    // #[filter(path = Book::status(), alias = "status")] pub statuses: Option<Vec<Status>>,
    // -----------------------------------------------------------------
}
