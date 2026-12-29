//! The books.

use zeste::prelude::*;

use super::{Category, CategoryId};

/// A book of the library.
#[derive(Debug, Clone, Model)]
#[model(table = "library_book")]
pub struct Book {
    pub id: BookId,
    #[column(max_length = 200)]
    pub title: String,
    /// In its page's address.
    #[column(max_length = 200, unique)]
    pub slug: String,
    pub year: i32,
    #[fk(Category)]
    pub category_id: CategoryId,
    /// On the shelves; lent otherwise.
    #[column(default = true, db_default = "true")]
    pub available: bool,
}
