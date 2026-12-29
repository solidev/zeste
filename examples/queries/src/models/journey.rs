//! The journeys; what follows the change of a journey's train.

use jiff::Timestamp;
use zeste::db::Error;
use zeste::db::hooks::ModelHook;
use zeste::prelude::*;

use super::{Reservation, Station, StationId, Train, TrainId};

// ANCHOR: hook
/// When a journey changes trains, the seats booked on it are given again.
pub struct ReseatPassengers;

impl ModelHook<Journey> for ReseatPassengers {
    const OLD: bool = true; // `updated` gets the row as it was

    async fn updated(db: &Db, old: Option<&Journey>, new: &Journey) -> Result<(), Error> {
        if old.is_some_and(|old| old.train_id != new.train_id) {
            let update = Update::<Reservation>::new()
                .set(Reservation::to_reseat(), true)
                .filter(Reservation::journey_id().eq(new.id));
            db.execute(&update).await?;
        }
        Ok(())
    }
}

/// A train that goes from a station to another.
#[derive(Debug, Clone, Model)]
#[model(table = "railway_journey", hooks(ReseatPassengers))]
pub struct Journey {
    pub id: JourneyId,
    #[column(max_length = 20, unique)]
    pub code: String,
    #[fk(Train)]
    pub train_id: TrainId,
    #[fk(Station)]
    pub origin_id: StationId,
    pub departs_at: Timestamp,
}
// ANCHOR_END: hook
