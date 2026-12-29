//! Book: the table `catalog_book`.

use crate::{Author, AuthorId};
use zeste::prelude::*;

/// Where a book is: on the shelves, or taken out of the catalogue.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, TextChoices)]
pub enum BookStatus {
    #[default]
    #[choice("available", "Available")]
    Available,
    #[choice("withdrawn", "Withdrawn")]
    Withdrawn,
}

/// A book of the library.
#[derive(Debug, Clone, Model)]
#[model(table = "catalog_book")]
pub struct Book {
    pub id: BookId,
    #[column(max_length = 200)]
    pub title: String,
    pub year: i32,
    #[fk(Author, on_delete = restrict)]
    pub author_id: AuthorId,
    #[column(max_length = 10, db_default = "'available'")]
    pub status: BookStatus,
}
