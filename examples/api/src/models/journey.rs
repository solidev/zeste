//! Journey: the table `railway_journey`.

use super::{Delay, Reservation, Station, StationId, Train, TrainId};
use jiff::Timestamp;
use zeste::prelude::*;

/// A train going from a station to another, once. Its driver and its
/// controller are users, as a station's manager is.
#[derive(Debug, Clone, Model)]
#[model(table = "railway_journey")]
#[reverse(name = delays, model = Delay, fk = "journey_id")]
#[reverse(name = reservations, model = Reservation, fk = "journey_id")]
pub struct Journey {
    pub id: JourneyId,
    #[column(max_length = 12, unique)]
    pub code: String,
    #[fk(Train, on_delete = restrict, reverse = journeys)]
    pub train_id: TrainId,
    #[fk(Station, on_delete = cascade)]
    pub origin_id: StationId,
    #[fk(Station, on_delete = cascade)]
    pub destination_id: StationId,
    pub departs_at: Timestamp,
    /// It has left: said by the signals (`POST /signals/departed`).
    #[column(db_default = "false")]
    pub departed: bool,
    #[fk(table = "auth_user", on_delete = set_null)]
    pub driver_id: Option<zeste::table_key!("auth_user")>,
    #[fk(table = "auth_user", on_delete = set_null)]
    pub controller_id: Option<zeste::table_key!("auth_user")>,
}
