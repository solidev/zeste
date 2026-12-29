//! Reservation serializers.

use booking_models::{Passenger, Reservation};
use timetable_models::Journey;

/// A passenger as a reservation shows them.
#[zeste::serializer(model = Passenger, fields(id, name, email), mandatory(id, name))]
pub struct PassengerOut;

/// A journey as a reservation shows it.
#[zeste::serializer(model = Journey, fields(id, code, status, departs_at), mandatory(id, code))]
pub struct JourneyBrief;

#[zeste::serializer(model = Reservation, fields = all, mandatory(id, code, status))]
pub struct ReservationOut {
    /// Who made it: only the staff sees it.
    pub booked_by_id: _,
    #[nested(key = journey_id, fields(id, code, departs_at), on_request)]
    pub journey_details: Option<JourneyBrief>,
    // A nullable key: no passenger, no details.
    #[nested(key = passenger_id, on_request)]
    pub passenger_details: Option<Option<PassengerOut>>,
}

/// What a reservation is made of. Its code, its status and who made it
/// are not here: the creation sets them, and `cancel` changes the status.
#[zeste::input(model = Reservation, fields(journey, wagon, passenger, goods, seat))]
pub struct ReservationIn {
    #[input(min = 1)]
    pub seat: _,
}
