//! What goes out of a reservation, and what can be written.

use crate::models::Reservation;

/// A reservation as it goes out.
#[zeste::serializer(model = Reservation, fields = all, mandatory(id, status))]
pub struct ReservationOut {
    #[nested(key = journey_id, on_request)]
    pub journey_details: Option<crate::journeys::JourneyOut>,
}

/// What a user books: a seat of a journey. Who books it is the request's
/// user; the status changes by `cancel`.
#[zeste::input(model = Reservation, fields(journey, seat))]
pub struct ReservationIn {
    #[input(min = 1)]
    pub seat: _,
}
