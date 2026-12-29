//! Train: the table `railway_train`.

use super::{Station, StationId, Wagon, tracked};
use zeste::prelude::*;

// ANCHOR: with-fields
/// A train: an engine and the wagons it pulls.
#[zeste::with_fields(tracked)]
#[derive(Debug, Clone, Model)]
#[model(table = "railway_train")]
#[reverse(name = wagons, model = Wagon, fk = "train_id")]
pub struct Train {
    pub id: TrainId,
    #[column(max_length = 10, unique)]
    pub number: String,
    #[column(max_length = 10)]
    pub kind: TrainKind,
    /// The station it is kept at.
    #[fk(Station, on_delete = restrict)]
    pub station_id: StationId,
}
// ANCHOR_END: with-fields

// ANCHOR: other
/// What a train carries. The fleet was loaded from an older register,
/// whose other kinds are kept as they were.
#[derive(Debug, Clone, Default, PartialEq, Eq, TextChoices)]
pub enum TrainKind {
    #[default]
    #[choice("passenger", "Passengers")]
    Passenger,
    #[choice("freight", "Goods")]
    Freight,
    #[choice(other)]
    Other(String),
}
// ANCHOR_END: other
