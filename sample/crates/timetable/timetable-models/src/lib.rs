//! The timetable: journeys, and where they stop.

mod journey;
mod stop;

pub use journey::*;
pub use stop::*;

/// The tables of this domain.
pub fn schema() -> Vec<zeste::schema::Table> {
    use zeste::schema::Table;
    vec![Table::of::<Journey>(), Table::of::<Stop>()]
}

/// The migrations of this domain: its tables, change after change.
pub fn migrations() -> zeste::migrations::Domain {
    zeste::migrations::domain!("timetable", schema())
}
