//! The tables: a file per model.

mod delay;
mod journey;
mod note;
mod region;
mod reservation;
mod station;
mod train;
mod wagon;

pub use delay::*;
pub use journey::*;
pub use note::*;
pub use region::*;
pub use reservation::*;
pub use station::*;
pub use train::*;
pub use wagon::*;

use zeste::schema::Table;

// ANCHOR: field-group
zeste::field_group! {
    tracked {
        #[column(db_default = "now()")]
        pub created: jiff::Timestamp,
        #[column(max_length = 30, db_default = "'{}'")]
        pub flags: Vec<String>,
    }
}
// ANCHOR_END: field-group

/// The tables of the application.
pub fn schema() -> Vec<Table> {
    vec![
        Table::of::<Region>(),
        Table::of::<Station>(),
        Table::of::<Note>(),
        Table::of::<Train>(),
        Table::of::<Wagon>(),
        Table::of::<Journey>(),
        Table::of::<Delay>(),
        Table::of::<Reservation>(),
    ]
}

/// Their migrations: PostGIS for the stations' positions, unaccent for the
/// searches that ignore accents.
pub fn migrations() -> zeste::migrations::Domain {
    zeste::migrations::domain!("railway", schema())
        .extension("postgis")
        .extension("unaccent")
}
