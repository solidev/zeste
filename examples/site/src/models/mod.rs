//! The library's tables, a file per table.

mod article;
mod book;
mod category;

pub use article::{Article, ArticleId};
pub use book::{Book, BookId};
pub use category::{Category, CategoryId};

use zeste::schema::Table;

/// Every table, for the migrations.
pub fn schema() -> Vec<Table> {
    vec![
        Table::of::<Category>(),
        Table::of::<Book>(),
        Table::of::<Article>(),
    ]
}

/// The migrations of those tables; `unaccent`, for the searches.
pub fn migrations() -> zeste::migrations::Domain {
    zeste::migrations::domain!("library", schema()).extension("unaccent")
}
