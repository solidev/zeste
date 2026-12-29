//! Wagon: the table `fleet_wagon`.

use crate::{Train, TrainId};
use zeste::prelude::*;

/// A wagon of a train: seats for passengers, or room for goods.
#[derive(Debug, Clone, Model)]
#[model(table = "fleet_wagon")]
// One wagon at each place of a train.
#[unique(on(train_id, position))]
#[check(name = "fleet_wagon_capacity_check", sql = "capacity > 0")]
pub struct Wagon {
    pub id: WagonId,
    #[fk(Train, on_delete = cascade)]
    pub train_id: TrainId,
    /// Its place in the train, from the engine.
    pub position: i32,
    /// `seats`, `sleeper` or `freight`.
    #[column(max_length = 10)]
    pub kind: String,
    /// Seats, or kilograms for a freight wagon.
    pub capacity: i32,
}

pub mod wagon_kind {
    pub const SEATS: &str = "seats";
    pub const SLEEPER: &str = "sleeper";
    pub const FREIGHT: &str = "freight";
}
