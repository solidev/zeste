//! The catalogue: authors and their books.

mod author;
mod book;
pub use author::*;
pub use book::*;

/// The tables of this domain.
pub fn schema() -> Vec<zeste::schema::Table> {
    vec![
        zeste::schema::Table::of::<Author>(),
        zeste::schema::Table::of::<Book>(),
    ]
}

/// The migrations of this domain: its tables, change after change.
pub fn migrations() -> zeste::migrations::Domain {
    zeste::migrations::domain!("catalog", schema()).extension("unaccent")
}
