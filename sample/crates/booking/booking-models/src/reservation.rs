//! Reservation: the table `booking_reservation`.

use crate::{Goods, GoodsId, Passenger, PassengerId};
use accounts_models::{User, UserId};
use fleet_models::{Wagon, WagonId};
use jiff::Timestamp;
use timetable_models::{Journey, JourneyId};
use zeste::api::Identity;
use zeste::db::types::Uuid;
use zeste::prelude::*;

/// A place on a journey: a seat for a passenger, or room in a freight
/// wagon for goods.
#[derive(Debug, Clone, Model)]
#[model(table = "booking_reservation", key = Uuid)]
// One or the other, never both.
#[check(
    name = "booking_reservation_one_subject_check",
    sql = "(passenger_id IS NULL) <> (goods_id IS NULL)"
)]
// A seat is booked once per journey: cancelled reservations do not count.
// A partial unique index, `ReservationUnique::JourneyIdWagonIdSeat`.
#[unique(
    on(journey_id, wagon_id, seat),
    where = "status = 'booked' AND seat IS NOT NULL",
    index,
    name = "booking_reservation_seat_idx"
)]
pub struct Reservation {
    pub id: ReservationId,
    #[column(max_length = 12, unique)]
    pub code: String,
    #[column(max_length = 10, db_default = "'booked'")]
    pub status: ReservationStatus,
    #[fk(Journey, on_delete = cascade, reverse = reservations)]
    pub journey_id: JourneyId,
    #[fk(Wagon, on_delete = restrict, reverse = reservations)]
    pub wagon_id: WagonId,
    #[fk(Passenger, on_delete = cascade, reverse = reservations)]
    pub passenger_id: Option<PassengerId>,
    #[fk(Goods, on_delete = cascade, reverse = reservations)]
    pub goods_id: Option<GoodsId>,
    pub seat: Option<i32>,
    /// Who made it.
    #[fk(User, on_delete = set_null, name = booked_by, reverse = reservations)]
    pub booked_by_id: Option<UserId>,
    #[column(db_default = "now()")]
    pub created: Timestamp,
    /// What the ticket machine signed, when it has: a binary column
    /// (`bytea`), sent in base64. Inputs from the model leave it out.
    pub signature: Option<zeste::db::types::Bytes>,
}

/// What a reservation is: Django's `models.TextChoices`. The column, the
/// answers, the filter's values and the OpenAPI document all come from
/// this declaration; a status that is not one of them does not compile.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, TextChoices)]
pub enum ReservationStatus {
    #[default]
    #[choice("booked", "Booked")]
    Booked,
    #[choice("cancelled", "Cancelled")]
    Cancelled,
}

impl Reservation {
    /// The reservations a user made.
    pub fn made_by(user: &Identity) -> Query<Reservation> {
        Query::new().filter(Reservation::booked_by_id().eq(user.id))
    }
}
