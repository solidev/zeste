//! The fleet: trains, their wagons, and the drivers.

mod driver;
mod train;
mod wagon;

pub use driver::*;
pub use train::*;
pub use wagon::*;

/// The tables of this domain.
pub fn schema() -> Vec<zeste::schema::Table> {
    use zeste::schema::Table;
    vec![
        Table::of::<Train>(),
        Table::of::<Wagon>(),
        Table::of::<Driver>(),
    ]
}

/// The migrations of this domain: its tables, change after change.
pub fn migrations() -> zeste::migrations::Domain {
    // unaccent for the trains' search, which ignores accents.
    zeste::migrations::domain!("fleet", schema()).extension("unaccent")
}
