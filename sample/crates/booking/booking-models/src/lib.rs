//! Booking: passengers, goods, and their reservations on journeys.

mod goods;
mod passenger;
mod reservation;

pub use goods::*;
pub use passenger::*;
pub use reservation::*;

/// The tables of this domain.
pub fn schema() -> Vec<zeste::schema::Table> {
    use zeste::schema::Table;
    vec![
        Table::of::<Passenger>(),
        Table::of::<Goods>(),
        Table::of::<Reservation>(),
    ]
}

/// The migrations of this domain: its tables, change after change.
pub fn migrations() -> zeste::migrations::Domain {
    zeste::migrations::domain!("booking", schema())
}

/// The keys `seed.sql` gives the rows keyed by UUIDs: passenger `n` is
/// `00000000-0000-7000-8000-00000000010n`, reservation `n`
/// `…-00000000020n`. What the tests and the book name them by.
pub mod seed {
    use super::{PassengerId, ReservationId};
    use zeste::db::types::Uuid;

    /// The seed's passenger `n` (1 to 9).
    pub fn passenger(n: u8) -> PassengerId {
        PassengerId::new(Uuid::from_u128(
            0x0000_0000_0000_7000_8000_0000_0000_0100 + u128::from(n),
        ))
    }

    /// The seed's reservation `n` (1 to 9).
    pub fn reservation(n: u8) -> ReservationId {
        ReservationId::new(Uuid::from_u128(
            0x0000_0000_0000_7000_8000_0000_0000_0200 + u128::from(n),
        ))
    }
}
