//! The shelves the books are on.

use zeste::prelude::*;

/// A category of books: a shelf.
#[derive(Debug, Clone, Model)]
#[model(table = "library_category")]
pub struct Category {
    pub id: CategoryId,
    #[column(max_length = 50, unique)]
    pub slug: String,
    #[column(max_length = 100)]
    pub name: String,
}
