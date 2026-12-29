//! Stop: the table `timetable_stop`.

use crate::{Journey, JourneyId};
use jiff::Timestamp;
use network_models::{Station, StationId};
use zeste::db::types::Interval;
use zeste::prelude::*;

/// A station a journey stops at on its way, in order.
#[derive(Debug, Clone, Model)]
#[model(table = "timetable_stop")]
#[unique(on(journey_id, rank))]
pub struct Stop {
    pub id: StopId,
    #[fk(Journey, on_delete = cascade)]
    pub journey_id: JourneyId,
    #[fk(Station, on_delete = restrict, reverse = stops)]
    pub station_id: StationId,
    pub rank: i32,
    pub arrives_at: Option<Timestamp>,
    /// How long the train stands there: an `interval` column.
    pub dwell: Option<Interval>,
}
