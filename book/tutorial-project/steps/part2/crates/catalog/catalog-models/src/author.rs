//! Author: the table `catalog_author`.

use crate::Book;
use zeste::prelude::*;

/// Someone who writes books.
#[derive(Debug, Clone, Model)]
#[model(table = "catalog_author")]
#[reverse(name = books, model = Book, fk = "author_id")]
pub struct Author {
    pub id: AuthorId,
    #[column(max_length = 100)]
    pub name: String,
}
