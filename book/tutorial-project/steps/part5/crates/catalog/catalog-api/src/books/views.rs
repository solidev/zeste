//! The books resource.

use catalog_models::Book;
use zeste::Resource;

use super::filters::BookFilters;
use super::serializers::{BookIn, BookOut};

/// Everyone reads the books; the staff writes them.
#[derive(Resource)]
#[resource(
    model = Book,
    path = "books",
    out = BookOut,
    filters = BookFilters,
    input = BookIn,
    delete
)]
#[rule(staff)]
#[rule(anyone, actions(list, retrieve))]
#[search(Book::title(), unaccent)]
#[search(Book::author().name(), unaccent)]
#[ordering(by(id, title, year), default("title"))]
pub struct BookResource;
