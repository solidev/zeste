//! Book: the table `catalog_book`.

use crate::{Author, AuthorId};
use zeste::db::jiff::Timestamp;
use zeste::prelude::*;

/// A book of the library.
#[derive(Debug, Clone, Model, serde::Serialize)]
#[model(table = "catalog_book")]
pub struct Book {
    pub id: BookId,
    #[column(max_length = 200)]
    pub title: String,
    /// The book's title in a URL: `the-dispossessed`.
    #[column(max_length = 200, unique)]
    pub slug: String,
    pub year: i32,
    #[fk(Author, on_delete = restrict)]
    pub author_id: AuthorId,
    /// On the shelves: not lent.
    #[column(db_default = "true")]
    pub available: bool,
    /// When the library got it.
    #[column(db_default = "now()")]
    pub added: Timestamp,
}
