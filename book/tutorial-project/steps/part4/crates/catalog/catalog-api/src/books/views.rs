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
#[search(Book::title(), unaccent)]
#[search(Book::author().name(), unaccent)]
#[ordering(by(id, title, year), default("title"))]
pub struct BookResource;
