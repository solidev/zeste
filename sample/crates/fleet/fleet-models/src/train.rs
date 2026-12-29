//! Train: the table `fleet_train`.

use crate::Wagon;
use network_models::{Station, StationId};
use zeste::prelude::*;

/// A train: an engine and the wagons it pulls.
#[derive(Debug, Clone, Model)]
#[model(table = "fleet_train")]
#[reverse(name = wagons, model = Wagon, fk = "train_id")]
pub struct Train {
    pub id: TrainId,
    #[column(max_length = 10, unique)]
    pub number: String,
    #[column(max_length = 100)]
    pub name: String,
    /// `passenger` or `freight`.
    #[column(max_length = 10)]
    pub kind: String,
    /// `active`, `maintenance` or `retired`.
    #[column(max_length = 12, db_default = "'active'", index)]
    pub status: String,
    /// The station it is kept at.
    #[fk(Station, on_delete = restrict, name = depot, reverse = depot_trains)]
    pub depot_id: StationId,
}
