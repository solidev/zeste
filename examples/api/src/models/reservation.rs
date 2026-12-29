//! Reservation: the table `railway_reservation`.

use super::{Journey, JourneyId};
use jiff::Timestamp;
use zeste::api::Identity;
use zeste::prelude::*;
use zeste_auth::models::{User, UserId};

/// A seat of a journey, for the user who booked it.
#[derive(Debug, Clone, Model)]
#[model(table = "railway_reservation")]
// A seat is booked once: a cancelled reservation does not count.
#[unique(
    on(journey_id, seat),
    where = "status = 'booked'",
    index,
    name = "railway_reservation_seat_idx"
)]
pub struct Reservation {
    pub id: ReservationId,
    #[fk(Journey, on_delete = cascade)]
    pub journey_id: JourneyId,
    pub seat: i32,
    #[column(max_length = 10, db_default = "'booked'")]
    pub status: Status,
    #[fk(User, on_delete = cascade, name = booked_by, reverse = reservations)]
    pub booked_by_id: UserId,
    #[column(db_default = "now()")]
    pub created: Timestamp,
}

// ANCHOR: choices
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, TextChoices)]
pub enum Status {
    #[default]
    #[choice("booked", "Booked")]
    Booked,
    #[choice("cancelled", "Cancelled")]
    Cancelled,
}
// ANCHOR_END: choices

impl Reservation {
    /// The reservations a user made.
    pub fn made_by(user: &Identity) -> Query<Reservation> {
        Query::new().filter(Reservation::booked_by_id().eq(user.id))
    }
}
