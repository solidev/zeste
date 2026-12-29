//! The books resource.

use catalog_models::Book;
use zeste::Resource;

use super::filters::BookFilters;
use super::serializers::{BookIn, BookOut};

/// Everyone reads and writes the books.
#[derive(Resource)]
#[resource(
    model = Book,
    path = "books",
    out = BookOut,
    filters = BookFilters,
    input = BookIn,
    delete
)]
#[rule(anyone)]
// zeste: syntax reminder, delete when done ----------------------------
// #[rule(anyone, actions(list, retrieve))]   reading is open, writing is not
// #[rule(group("managers_*"))]               a group, by its slug
// #[search(Book::name(), unaccent)]
// #[ordering(by(id, name), default("name"))]
// ---------------------------------------------------------------------
pub struct BookResource;
