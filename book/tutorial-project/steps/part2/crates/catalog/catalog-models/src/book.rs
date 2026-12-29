//! Book: the table `catalog_book`.

use crate::{Author, AuthorId};
use zeste::prelude::*;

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
}
