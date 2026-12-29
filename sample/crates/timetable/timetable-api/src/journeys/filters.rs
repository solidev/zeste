//! Journey filters.

use fleet_models::TrainId;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan as _};
use network_models::StationId;
use timetable_models::Journey;
use zeste::FilterSet;
use zeste::db::types::Interval;
use zeste::prelude::*;

#[derive(Debug, Default, FilterSet)]
#[filterset(model = Journey)]
pub struct JourneyFilters {
    /// One of these statuses.
    #[filter(path = Journey::status(), alias = "status")]
    pub statuses: Option<Vec<String>>,
    #[filter(path = Journey::origin_id())]
    pub origin: Option<StationId>,
    #[filter(path = Journey::destination_id())]
    pub destination: Option<StationId>,
    #[filter(path = Journey::train_id())]
    pub train: Option<TrainId>,
    /// Journeys that leave in that year (UTC): a part of a date as the
    /// filter's path, Django's `departs_at__year`.
    #[filter(path = Journey::departs_at().year())]
    pub year: Option<i32>,
    /// Journeys that stand at least this long at one of their stops
    /// (`PT2M`, `00:02:00`): an interval, through a relation to many.
    #[filter(path = Journey::stops().dwell(), lookup = ge)]
    pub dwell_ge: Option<Interval>,
    /// Journeys that leave on that day.
    #[filter(method = on_day)]
    pub day: Option<Date>,
    /// Journeys that call at one of these stations: where they start,
    /// where they end, or where they stop.
    #[filter(method = through)]
    pub through: Option<Vec<StationId>>,
    /// Journeys whose stations are at least this many kilometres apart.
    #[filter(method = longer_than)]
    pub min_km: Option<f64>,
}

/// `min_km`: origin and destination further apart than this.
pub fn longer_than(q: Query<Journey>, km: f64) -> Query<Journey> {
    q.filter(
        !Journey::origin()
            .position()
            .within_meters_of(Journey::destination().position(), km * 1000.0),
    )
}

/// `day`: the journeys that leave between midnight and midnight (UTC).
pub fn on_day(q: Query<Journey>, day: Date) -> Query<Journey> {
    let start = midnight(day);
    let end = midnight(day.saturating_add(1.day()));
    q.filter(Journey::departs_at().ge(start) & Journey::departs_at().lt(end))
}

/// The midnight a day begins with (UTC); a day at the end of the calendar,
/// which has none, the last moment there is.
fn midnight(day: Date) -> Timestamp {
    TimeZone::UTC
        .to_timestamp(day.at(0, 0, 0, 0))
        .unwrap_or(Timestamp::MAX)
}

/// `through`: a filter through a many relation never repeats a journey.
pub fn through(q: Query<Journey>, stations: &[StationId]) -> Query<Journey> {
    let these = || stations.iter().copied();
    q.filter(
        Journey::origin_id().in_(these())
            | Journey::destination_id().in_(these())
            | Journey::stops().any(|stop| stop.station_id().in_(these())),
    )
}
