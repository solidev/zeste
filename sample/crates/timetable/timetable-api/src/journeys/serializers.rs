//! Journey serializers.

use booking_models::{JourneyReservations as _, ReservationStatus};
use network_shared::StationBrief;
use timetable_models::{Journey, Stop};
use zeste::db::types::Interval;

/// A stop as its journey shows it.
#[zeste::serializer(model = Stop, fields = all, mandatory(id))]
pub struct StopOut {
    /// How long the train stands there: ISO 8601, `PT2M`.
    pub dwell: _,
}

#[zeste::serializer(model = Journey, fields = all, mandatory(id, code, status))]
pub struct JourneyOut {
    #[nested(key = origin_id, fields(id, code, name), on_request)]
    pub origin_details: Option<StationBrief>,
    #[nested(key = destination_id, fields(id, code, name), on_request)]
    pub destination_details: Option<StationBrief>,

    /// Where it stops on the way, in order.
    #[nested(
        many,
        by = Stop::journey_id(),
        fields(id, station, rank, arrives_at, dwell),
        on_request
    )]
    pub stops_details: Option<Vec<StopOut>>,

    /// The reservations still standing: a relation the booking domain
    /// gives the journeys.
    #[annotated(
        expr = Journey::reservations().filter(|r| r.status().eq(ReservationStatus::Booked)).count(),
        on_request
    )]
    pub reservations_count: Option<i64>,

    /// From its origin to its destination as the crow flies, in metres:
    /// PostGIS's distance between two columns, through two relations.
    #[annotated(
        expr = Journey::origin().position().distance(Journey::destination().position()),
        on_request
    )]
    pub distance: Option<Option<f64>>,

    /// How long it takes: an interval computed by the database
    /// (`arrives_at - departs_at`), ISO 8601.
    #[annotated(expr = Journey::arrives_at() - Journey::departs_at(), on_request)]
    pub duration: Option<Interval>,
}

/// What can be written on a journey. Its times also change through the
/// `delay` action.
#[zeste::input(model = Journey, fields = all)]
pub struct JourneyIn {
    #[input(choices("planned", "running", "arrived", "cancelled"))]
    pub status: _,
}
