//! Wagon: the table `railway_wagon`.

use super::{Train, TrainId};
use zeste::prelude::*;

/// A wagon of a train.
#[derive(Debug, Clone, Model)]
#[model(table = "railway_wagon")]
// One wagon at each place of a train.
#[unique(on(train_id, position))]
pub struct Wagon {
    pub id: WagonId,
    #[fk(Train, on_delete = cascade)]
    pub train_id: TrainId,
    /// Its place in the train, from the engine.
    pub position: i32,
    pub seats: i32,
}
