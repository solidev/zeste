//! The reservations.

use zeste::prelude::*;

use super::{Journey, JourneyId};

/// A seat of a journey, booked.
#[derive(Debug, Clone, Model)]
#[model(table = "railway_reservation")]
#[unique(name = "one_booking_per_seat", on(journey_id, seat))]
pub struct Reservation {
    pub id: ReservationId,
    #[fk(Journey, on_delete = cascade)]
    pub journey_id: JourneyId,
    pub seat: i32,
    #[column(max_length = 100)]
    pub passenger: String,
    /// The journey changed trains: another seat is to be given.
    #[column(default = false, db_default = "false")]
    pub to_reseat: bool,
}
