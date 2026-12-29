//! The loans: who borrowed which book.

mod loan;
pub use loan::*;

/// The tables of this domain.
pub fn schema() -> Vec<zeste::schema::Table> {
    vec![zeste::schema::Table::of::<Loan>()]
}

/// The migrations of this domain: its tables, change after change.
pub fn migrations() -> zeste::migrations::Domain {
    zeste::migrations::domain!("lending", schema())
}
